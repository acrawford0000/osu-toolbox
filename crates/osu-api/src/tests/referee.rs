use super::{GRANT, Reply, hosts, hosts_with};
use crate::{Error, referee::Action};

const NEGOTIATE: &str = r#"{"negotiateVersion":1,"connectionId":"unused","connectionToken":"fixture-id","availableTransports":[{"transport":"LongPolling","transferFormats":["Text","Binary"]}]}"#;
const SCOPED: &str = r#"{"access_token":"fixture-ref","expires_in":3600}"#;
const ROOM: &str = concat!(
    r#"{"type":3,"invocationId":"1","result":{"room_id":44,"name":"Fixture","password":"fixture-room-secret","state":{"locked":false},"referees":[{"user_id":66}],"players":[{"user_id":21,"status":"ready","team":"red"}],"playlist":[{"id":1,"order":0,"was_played":false,"beatmap_id":987}]}}"#,
    "\x1e",
);
const LIST: &str = "{\"type\":3,\"invocationId\":\"2\",\"result\":{\"room_ids\":[44]}}\x1e";
const ACK: &str = "{\"type\":3,\"invocationId\":\"3\"}\x1e";

fn join_replies<'a>(completion: &'a str) -> Vec<Reply<'a>> {
    vec![
        (200, GRANT),
        (200, SCOPED),
        (200, NEGOTIATE),
        (200, ""),
        (200, ""),
        (200, "{}\x1e"),
        (200, ""),
        (200, completion),
    ]
}

#[test]
fn referee_session_is_private_scoped_and_applies_events_in_order() {
    let events = concat!(
        "{\"type\":6}\x1e",
        "{\"type\":1,\"target\":\"UserJoined\",\"arguments\":[{\"room_id\":44,\"user_id\":66}]}\x1e",
        "{\"type\":1,\"target\":\"UserJoined\",\"arguments\":[{\"room_id\":44,\"user_id\":77}]}\x1e",
        "{\"type\":1,\"target\":\"RefereeAdded\",\"arguments\":[{\"room_id\":44,\"user_id\":77}]}\x1e",
        "{\"type\":1,\"target\":\"RefereeRemoved\",\"arguments\":[{\"room_id\":44,\"user_id\":66}]}\x1e",
        "{\"type\":1,\"target\":\"UserJoined\",\"arguments\":[{\"room_id\":44,\"user_id\":66}]}\x1e",
        "{\"type\":1,\"target\":\"UserLeft\",\"arguments\":[{\"room_id\":44,\"user_id\":66}]}\x1e",
        "{\"type\":1,\"target\":\"UserJoined\",\"arguments\":[{\"room_id\":44,\"user_id\":33}]}\x1e",
        "{\"type\":1,\"target\":\"UserTeamChanged\",\"arguments\":[{\"room_id\":44,\"user_id\":33,\"team\":\"blue\"}]}\x1e",
        "{\"type\":1,\"target\":\"UserStatusChanged\",\"arguments\":[{\"room_id\":44,\"user_id\":33,\"status\":\"playing\"}]}\x1e",
        "{\"type\":1,\"target\":\"UserLeft\",\"arguments\":[{\"room_id\":45,\"user_id\":21}]}\x1e",
    );
    let mut replies = join_replies(ROOM);
    replies.extend([
        (200, ""),
        (200, events),
        (200, LIST),
        (200, ""),
        (200, ACK),
        (202, ""),
    ]);
    let (api, _, _, worker) = hosts(replies);
    api.connect("1", "fixture-secret".into()).unwrap();
    let mut desk = api.join_referee(44).unwrap();
    assert_eq!(desk.room().beatmap_id, Some(987));
    desk.control(Action::Timer { seconds: 30 }).unwrap();
    let view = serde_json::to_value(desk.room()).unwrap();
    assert_eq!(view["players"][1]["userId"], 33);
    assert_eq!(view["players"][1]["status"], "playing");
    assert_eq!(view["players"][1]["team"], "blue");
    assert_eq!(desk.room().players.len(), 2);
    assert!(!view.to_string().contains("fixture-"));
    desk.disconnect().unwrap();
    assert!(api.status().unwrap().connected);
    let requests = worker.join().unwrap();
    assert!(requests[0].contains("scope=public"));
    assert!(requests[1].contains("scope=delegate+multiplayer.write_manage"));
    assert!(requests[2].starts_with("POST /referee/negotiate?negotiateVersion=1 "));
    for request in &requests[2..] {
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer fixture-ref")
        );
        assert!(!request.contains("fixture-secret"));
        assert!(!request.contains("fixture-bearer"));
    }
    assert!(requests[3].starts_with("GET /referee?id=fixture-id "));
    assert!(requests[4].contains("\"protocol\":\"json\""));
    assert!(requests[6].contains("\"target\":\"JoinRoom\""));
    assert!(requests[8].contains("\"target\":\"ListRooms\""));
    assert!(requests[11].contains("\"target\":\"StartTimer\""));
    assert!(requests[11].contains("\"arguments\":[44,{\"duration\":30}]"));
    assert!(requests[13].starts_with("DELETE /referee?id=fixture-id "));
}

#[test]
fn referee_denied_command_preserves_later_roster_events_in_the_same_poll() {
    let denied = concat!(
        "{\"type\":3,\"invocationId\":\"3\",\"error\":\"fixture-denied\"}\x1e",
        "{\"type\":1,\"target\":\"UserLeft\",\"arguments\":[{\"room_id\":44,\"user_id\":21}]}\x1e",
    );
    let mut replies = join_replies(ROOM);
    replies.extend([
        (200, ""),
        (200, LIST),
        (200, ""),
        (200, denied),
        (200, ""),
        (
            200,
            "{\"type\":3,\"invocationId\":\"4\",\"result\":{\"room_ids\":[44]}}\x1e",
        ),
        (202, ""),
    ]);
    let (api, _, _, worker) = hosts(replies);
    api.connect("1", "fixture-secret".into()).unwrap();
    let mut desk = api.join_referee(44).unwrap();
    assert_eq!(desk.room().players[0].user_id, 21);
    assert_eq!(desk.control(Action::Abort), Err(Error::RefereeAction));
    desk.poll().unwrap();
    assert!(desk.room().players.is_empty());
    desk.disconnect().unwrap();
    let requests = worker.join().unwrap();
    assert!(requests[12].contains("\"target\":\"ListRooms\""));
}

#[test]
fn referee_rechecks_assigned_room_and_local_revocation_before_control() {
    let mut replies = join_replies(ROOM);
    replies.extend([
        (200, ""),
        (
            200,
            "{\"type\":3,\"invocationId\":\"2\",\"result\":{\"room_ids\":[45]}}\x1e",
        ),
    ]);
    let (api, other, _, worker) = hosts(replies);
    api.connect("1", "fixture-secret".into()).unwrap();
    let mut desk = api.join_referee(44).unwrap();
    assert_eq!(
        desk.control(Action::Timer { seconds: 0 }),
        Err(Error::RefereeInput)
    );
    assert_eq!(desk.control(Action::Abort), Err(Error::RefereeAccess));
    other.disconnect().unwrap();
    assert_eq!(desk.control(Action::Abort), Err(Error::Disconnected));
    let requests = worker.join().unwrap();
    assert_eq!(requests.len(), 10);
    assert!(requests.iter().all(|req| !req.contains("AbortMatch")));
}

#[test]
fn referee_rejects_unknown_methods_raw_errors_and_wrong_completions() {
    for invalid in [
        r#"{"type":"closeRoom"}"#,
        r#"{"type":"timer","seconds":10,"target":"AbortMatch"}"#,
        r#"{"type":"move","userId":33,"team":"green"}"#,
    ] {
        assert!(serde_json::from_str::<Action>(invalid).is_err());
    }
    for (completion, error) in [
        (
            "{\"type\":3,\"invocationId\":\"1\",\"error\":\"fixture-room-secret\"}\x1e",
            Error::RefereeAccess,
        ),
        ("{\"type\":3,\"invocationId\":\"2\"}\x1e", Error::Response),
        ("{\"type\":3,\"invocationId\":\"1\"}", Error::Response),
        (
            "{\"type\":7,\"error\":\"fixture-room-secret\"}\x1e",
            Error::Network,
        ),
        (
            "{\"type\":3,\"invocationId\":\"1\",\"result\":{\"room_id\":56}}\x1e",
            Error::Response,
        ),
    ] {
        let (api, _, _, worker) = hosts(join_replies(completion));
        api.connect("1", "fixture-secret".into()).unwrap();
        assert_eq!(api.join_referee(44).err(), Some(error));
        assert_eq!(worker.join().unwrap().len(), 8);
    }
}

#[test]
fn referee_rejects_redirects_oversized_responses_and_disabled_clients() {
    let (api, _, _, worker) = hosts_with(
        vec![(200, GRANT), (200, SCOPED), (200, NEGOTIATE)],
        |_, index, size| {
            if index == 3 {
                *size = 524_289
            }
        },
    );
    assert!(matches!(api.join_referee(1), Err(Error::Disconnected)));
    assert!(matches!(api.join_referee(0), Err(Error::RefereeInput)));
    api.connect("1", "fixture-secret".into()).unwrap();
    assert!(matches!(api.join_referee(44), Err(Error::Response)));
    assert_eq!(worker.join().unwrap().len(), 3);
    let (api, _, _, worker) = hosts(vec![(200, GRANT), (200, SCOPED), (302, "")]);
    api.connect("1", "fixture-secret".into()).unwrap();
    assert!(matches!(api.join_referee(44), Err(Error::Network)));
    assert_eq!(worker.join().unwrap().len(), 3);
}
