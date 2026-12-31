//! User-selected web overlay downloads. Only the compiled catalog can choose
//! a repository, revision or subtree. No downloaded code runs in Toolbox.
use super::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::{Client, Url, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
mod folder;
pub use folder::{Destination, Status};

const INDEX: &str = include_str!("../../../modules/pp-counter/src/community.json");
const INVALID: &str = "This overlay package is incomplete or unsupported. No files were installed.";
const NETWORK: &str = "Could not reach the overlay source. Check your connection and retry.";
const MAX_FILE: usize = 12 * 1024 * 1024;
const MAX_PACK: usize = 24 * 1024 * 1024;

/// Only provider repositories with a reviewed snapshot are reachable.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// tosu's official counters repository.
    Tosu,
    /// StreamCompanion's official web overlays.
    Stream,
}
impl Provider {
    fn source(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Tosu => (
                "tosuapp/counters",
                "530924582a0bed4015293c92449ee029bdf8419f",
                "counters",
            ),
            Self::Stream => (
                "Piotrekol/StreamCompanion-overlays",
                "a88268b44741be9b168bf1b90f6d433f78d75d87",
                "overlays",
            ),
        }
    }
    /// Recommended destination in the external companion.
    pub fn prompt(self) -> &'static str {
        match self {
            Self::Tosu => "Choose tosu’s static folder",
            Self::Stream => "Choose StreamCompanion’s Files/Web/overlays folder",
        }
    }
}
/// Exact package selected in the embedded index.
#[derive(Deserialize, Debug)]
pub struct Entry {
    provider: Provider,
    id: String,
    folder: String,
    tree: String,
    bytes: usize,
    count: usize,
    preview: String,
}
/// Resolve an identifier locally. No paths or URLs are accepted from IPC.
///
/// # Errors
/// The identifier is not in this provider's snapshot.
pub fn lookup(provider: Provider, id: &str) -> Result<Entry> {
    entries(provider)?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or(INVALID)
}
fn entries(provider: Provider) -> Result<Vec<Entry>> {
    let rows: Vec<Entry> = serde_json::from_str(INDEX).map_err(|_| INVALID)?;
    Ok(rows
        .into_iter()
        .filter(|e| e.provider == provider)
        .collect())
}

#[derive(Deserialize)]
struct Tree {
    sha: String,
    truncated: bool,
    tree: Vec<Node>,
}
#[derive(Deserialize)]
struct Node {
    path: String,
    mode: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
    size: Option<usize>,
}
fn component(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !base.is_empty()
        && name.len() <= 128
        && !name.ends_with(['.', ' '])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._-,\'".contains(&b))
        && !matches!(base.as_str(), "AUX" | "CON" | "PRN" | "NUL")
        && !(base.len() == 4
            && (base.starts_with("LPT") || base.starts_with("COM"))
            && base.as_bytes()[3].is_ascii_digit())
}
fn asset(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("");
    name == "LICENSE"
        || name.rsplit_once('.').is_some_and(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "html"
                    | "css"
                    | "scss"
                    | "svelte"
                    | "js"
                    | "json"
                    | "md"
                    | "txt"
                    | "svg"
                    | "png"
                    | "gif"
                    | "jpg"
                    | "ico"
                    | "ttf"
                    | "otf"
                    | "woff"
                    | "woff2"
                    | "eot"
            )
        })
}
fn manifest(entry: &Entry, bytes: &[u8]) -> Result<Vec<Node>> {
    let tree: Tree = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    if tree.truncated
        || tree.sha != entry.tree
        || tree.tree.len() > 1024
        || !component(&entry.folder)
    {
        return Err(INVALID);
    }
    let mut seen = HashMap::new();
    let mut folders = HashSet::new();
    let mut total = 0usize;
    let mut files = Vec::new();
    for node in tree.tree {
        let key = node.path.to_ascii_lowercase();
        if node.path.len() > 200
            || node.path.split('/').count() > 12
            || !node.path.split('/').all(component)
            || seen.insert(key, node.kind == "tree").is_some()
        {
            return Err(INVALID);
        }
        match (node.kind.as_str(), node.mode.as_str()) {
            ("tree", "040000") => {
                folders.insert(node.path);
            }
            ("blob", "100644") if asset(&node.path) => {
                let length = node.size.filter(|n| *n <= MAX_FILE).ok_or(INVALID)?;
                total = total
                    .checked_add(length)
                    .filter(|n| *n <= MAX_PACK)
                    .ok_or(INVALID)?;
                files.push(node);
            }
            _ => return Err(INVALID),
        }
    }
    if files.len() != entry.count
        || files.len() > 400
        || total != entry.bytes
        || !files.iter().any(|n| n.path == "index.html")
        || (entry.provider == Provider::Tosu && !files.iter().any(|n| n.path == "metadata.txt"))
    {
        return Err(INVALID);
    }
    for node in &files {
        for (i, _) in node.path.match_indices('/') {
            if !folders.contains(&node.path[..i]) {
                return Err(INVALID);
            }
        }
    }
    Ok(files)
}
pub(crate) fn client() -> Result<Client> {
    Client::builder()
        .user_agent("osu-toolbox-pp-counter")
        .redirect(Policy::none())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| NETWORK)
}
pub(crate) async fn fetch(http: &Client, url: Url, max: usize) -> Result<Vec<u8>> {
    let mut response = http.get(url).send().await.map_err(|_| NETWORK)?;
    match response.status().as_u16() {
        200 => {}
        403 | 429 => return Err("The overlay source is limiting requests. Try again later."),
        _ => return Err(NETWORK),
    }
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err(INVALID);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if chunk.len() > max - bytes.len() {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
fn raw(provider: Provider, path: &str) -> Result<Url> {
    let (repo, commit, _) = provider.source();
    let mut url = Url::parse(&format!(
        "https://raw.githubusercontent.com/{repo}/{commit}"
    ))
    .map_err(|_| INVALID)?;
    url.path_segments_mut()
        .map_err(|_| INVALID)?
        .extend(path.split('/'));
    Ok(url)
}
// Compare the Git blob identity returned by the pinned tree, including the
// standard Git object header. The trust boundary remains HTTPS + the catalog.
fn verify(node: &Node, bytes: &[u8]) -> Result<()> {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", bytes.len()));
    hash.update(bytes);
    if node.size != Some(bytes.len()) || format!("{:x}", hash.finalize()) != node.sha {
        return Err(INVALID);
    }
    Ok(())
}
/// Complete in-memory download. Only checked files can be published.
pub struct Package {
    entry: Entry,
    files: Vec<(String, Vec<u8>)>,
}
impl Entry {
    /// Folder name used for the new copy. SC_ names are reserved for provider updates.
    pub fn folder(&self) -> String {
        match self.provider {
            Provider::Tosu => self.folder.clone(),
            Provider::Stream => format!("Toolbox-{}", self.folder.trim_start_matches("SC_")),
        }
    }
    /// Download a bounded static thumbnail for the inspector.
    ///
    /// # Errors
    /// No supported static image exists or the source failed.
    pub async fn preview(&self) -> Result<String> {
        if !self.preview.starts_with(".github/images/") {
            return Err(INVALID);
        }
        let bytes = fetch(
            &client()?,
            raw(self.provider, &self.preview)?,
            3 * 1024 * 1024,
        )
        .await?;
        let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if bytes.starts_with(&[255, 216, 255]) {
            "jpeg"
        } else {
            return Err(INVALID);
        };
        Ok(format!(
            "data:image/{mime};base64,{}",
            STANDARD.encode(bytes)
        ))
    }
    /// Fetch one complete overlay and its notices. Dropping the future cancels network work.
    ///
    /// # Errors
    /// Rejects changed, incomplete, unsafe and oversized trees or failed requests.
    pub async fn download(self) -> Result<Package> {
        let (repo, _, base) = self.provider.source();
        let http = client()?;
        let tree = Url::parse(&format!(
            "https://api.github.com/repos/{repo}/git/trees/{}?recursive=1",
            self.tree
        ))
        .map_err(|_| INVALID)?;
        let files = manifest(&self, &fetch(&http, tree, 512 * 1024).await?)?;
        let mut results: Vec<_> = stream::iter(files)
            .map(|node| {
                let url = raw(
                    self.provider,
                    &format!("{base}/{}/{}", self.folder, node.path),
                );
                let http = &http;
                async move {
                    let bytes = fetch(http, url?, node.size.ok_or(INVALID)?).await?;
                    verify(&node, &bytes)?;
                    Ok::<_, &'static str>((node.path, bytes))
                }
            })
            .buffer_unordered(4)
            .try_collect()
            .await?;
        if self.provider == Provider::Stream {
            let license = fetch(&http, raw(self.provider, "LICENSE")?, 16 * 1024).await?;
            verify(
                &Node {
                    path: "LICENSE".into(),
                    mode: "100644".into(),
                    kind: "blob".into(),
                    size: Some(1072),
                    sha: "65be508080a42856b5b63363461885aad705e0b2".into(),
                },
                &license,
            )?;
            results.push(("StreamCompanion-LICENSE.txt".into(), license));
        }
        Ok(Package {
            entry: self,
            files: results,
        })
    }
}
#[cfg(test)]
mod tests;
