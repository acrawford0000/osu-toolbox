//! Native commands exercised through Tauri without a live account or services.
use super::*;
use chart_data::{Series, Snapshot};
use chart_engine::{Line, Ruleset, Status};
use osu_api::OsuApi;
use osu_track::TrackClient;
use serde_json::{Value, json};
use tauri::{
    WebviewWindowBuilder, async_runtime,
    ipc::{CallbackFn, IpcResponse},
    test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets},
    webview::InvokeRequest,
};

fn offline() -> Session {
    // The empty in-memory vault prevents even loopback requests.
    let session = Session::default();
    let chart = Chart::with_clients(OsuApi::fixture(1), TrackClient::fixture(2));
    assert!(session.chart.set(chart).is_ok());
    session
}

#[test]
fn native_commands_validate_arguments_and_keep_failed_rows_editable() {
    let app = mock_builder()
        .manage(offline())
        .invoke_handler(tauri::generate_handler![
            commands::chart_players,
            commands::chart_add,
            commands::chart_mode,
            commands::chart_retry,
            commands::chart_update,
            commands::chart_remove,
            commands::chart_visible,
            commands::chart_clear,
            commands::chart_comparison,
        ])
        .build(mock_context(noop_assets()))
        .expect("test host");
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("test window");
    let invoke = |cmd: &str, body: Value| {
        let request = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .expect("local URL"),
            body: body.into(),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.into(),
        };
        get_ipc_response(&window, request)
            .map(|response| response.deserialize::<Value>().expect("JSON payload"))
    };
    assert!(invoke("chart_add", json!({"name":"Nori","mode":4})).is_err());
    assert!(invoke("chart_add", json!({"name":"Nori","mode":0,"update":"yes"})).is_err());
    assert!(invoke("chart_add", json!({"name":"x".repeat(65),"mode":0})).is_err());
    assert!(invoke("chart_comparison", json!({"metric":"unknown"})).is_err());
    assert!(invoke("chart_remove", json!({"key":-1})).is_err());
    assert_eq!(invoke("chart_players", json!({})), Ok(json!([])));

    let disconnected = json!(osu_api::Error::Disconnected.to_string());
    assert_eq!(
        invoke("chart_add", json!({"name":"Nori","mode":0})),
        Err(disconnected.clone())
    );
    assert_eq!(
        invoke("chart_mode", json!({"key":1,"mode":2})),
        Err(disconnected.clone())
    );
    for cmd in ["chart_retry", "chart_update"] {
        assert_eq!(invoke(cmd, json!({"key":1})), Err(disconnected.clone()));
    }
    assert_eq!(
        invoke("chart_visible", json!({"key":1,"visible":false})),
        Ok(Value::Null)
    );
    assert_eq!(
        invoke("chart_players", json!({})),
        Ok(
            json!([{"key":1,"name":"Nori","profile":null,"mode":2,"visible":false,
            "status":"failed","snapshots":0,"message":disconnected}])
        )
    );
    assert_eq!(
        invoke("chart_comparison", json!({"metric":"count_rank_ss"})),
        Ok(json!([]))
    );
    assert_eq!(invoke("chart_remove", json!({"key":1})), Ok(Value::Null));
    assert_eq!(invoke("chart_players", json!({})), Ok(json!([])));
    assert_eq!(
        invoke("chart_add", json!({"name":"Kiri","mode":1,"update":true})),
        Err(disconnected.clone())
    );
    assert_eq!(
        invoke("chart_add", json!({"name":"Sumi","mode":3,"update":false})),
        Err(disconnected)
    );
    assert_eq!(invoke("chart_clear", json!({})), Ok(Value::Null));
    assert_eq!(invoke("chart_players", json!({})), Ok(json!([])));
}

#[test]
fn lazy_client_lifecycle_is_safe_from_an_async_command() {
    async_runtime::block_on(async {
        let session = Session::default();
        let roster = session
            .chart()
            .await
            .expect("lazy session")
            .players()
            .expect("empty roster");
        assert!(roster.is_empty());
        drop(session);
    });
}

#[test]
fn a_queued_load_is_visible_and_clear_cancels_it_before_network_work() {
    let session = Arc::new(offline());
    async_runtime::block_on(async {
        let hold = session
            .workers
            .acquire_many(2)
            .await
            .expect("hold both workers");
        let (signal, mut ready) = async_runtime::channel(1);
        let next = Arc::clone(&session);
        let task = async_runtime::spawn(async move {
            next.load(|chart| {
                let work = chart.add("Nori", Ruleset::Osu)?;
                signal.try_send(()).expect("signal reservation");
                Ok(work)
            })
            .await
        });
        assert_eq!(ready.recv().await, Some(()));
        let chart = session.chart().await.expect("session");
        assert_eq!(
            chart.players().expect("reserved")[0].status,
            Status::Loading
        );
        session.edit(Chart::clear).await.expect("clear");
        drop(hold);
        assert_eq!(task.await.expect("task"), Ok(()));
        assert!(chart.players().expect("cleared").is_empty());
        let _full = session.pending.acquire_many(40).await.expect("fill queue");
        assert_eq!(
            session.load(|c| c.add("Kiri", Ruleset::Taiko)).await,
            Err(BUSY.into())
        );
        assert!(chart.players().expect("no reservations").is_empty());
    });
}

#[test]
fn full_resolution_json_preserves_score_strings_and_enforces_the_display_budget() {
    let metric = Metric::TotalScore;
    let history = [
        Snapshot {
            timestamp: 30,
            total_score: Some(9_007_199_254_740_993),
            ..Snapshot::default()
        },
        Snapshot {
            timestamp: 10,
            total_score: Some(0),
            ..Snapshot::default()
        },
        Snapshot {
            timestamp: 20,
            ..Snapshot::default()
        },
    ];
    let data = Comparison {
        metric,
        lines: vec![Line {
            key: serde_json::from_value(json!(9)).expect("valid session key"),
            series: Series::new(&history, metric),
        }],
    };
    let body = snapshot(&data, MAX_RESPONSE)
        .expect("response")
        .body()
        .expect("body");
    assert_eq!(
        body.deserialize::<Value>().expect("points"),
        json!([{"key":9,"points":[{"timestamp":10,"value":"0"},
            {"timestamp":30,"value":"9007199254740993"}]}])
    );
    assert!(snapshot(&data, 64).is_err());
}
