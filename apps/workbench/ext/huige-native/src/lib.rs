//! Native Shell bridge. No arbitrary files, raw endpoints, SQL or credentials enter JS.
use std::{
    collections::HashMap,
    io::{self, Error, ErrorKind},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use huige_agent::intent::apply_local_brief;
use huige_core::{
    agent_tools::runtime::{Access, Mutation},
    prompt_writer::PromptModel,
    storage::LocalStore,
    sync::{Origin, PromptPatch, PromptSnapshot, Store},
};
use nsh_core::prelude::*;

mod api_config;
mod assistant;
use assistant::{AgentReply, AgentTask};
pub use api_config::{ApiProbe, ApiSettingsSnapshot, ChatApiSave, ChatApiView, ImageApiSave, ImageApiView};
mod live_image;
mod banana;
/// Windows CLI delegates explicitly approved calls to the desktop transport.
pub fn approved_layer_request(raw:&str)->io::Result<String>{
    let root=LocalStore::default_root().ok_or_else(||Error::other("找不到数据目录"))?;
    banana::generate(Origin::Cli,root,HashMap::new(),raw)
}
pub use live_image::{mcp_image, LiveCharacter, LiveImageEdit, LiveImageHistory, LiveImageOffer, LiveImageResult};
mod sample;
mod shelf;
mod tag_shelf;
pub use tag_shelf::TagHit;
mod comic;
use comic::{ComicState, ComicMutation};
use shelf::{CanvasOriginal, Card, Shelf};

#[native_module("huige-native")]
fn native(registry: &mut Registry) {
    registry.class::<Studio>();
}

// JS numbers cannot represent the full SQLite INTEGER range.
fn revision(value: &str) -> io::Result<i64> {
    value
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0 && n.to_string() == value)
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "无效的版本号"))
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Draft {
    pub version: String,
    pub positive: String,
    pub negative: String,
    pub undo_version: Option<String>,
}

impl From<PromptSnapshot> for Draft {
    fn from(value: PromptSnapshot) -> Self {
        Self {
            version: value.version.to_string(),
            positive: value.positive,
            negative: value.negative,
            undo_version: value.undo_version.map(|n| n.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Edit {
    pub expected_version: String,
    pub positive: Option<String>,
    pub negative: Option<String>,
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Delta {
    pub snapshot: Draft,
    pub next_version: String,
    pub has_more: bool,
    pub reset: bool,
    /// Origin of the last prompt edit on this event page, not of other edits.
    pub origin: Option<String>,
}

#[derive(Default)]
struct Workspace {
    shelf_cache: shelf::Cache,
    preview_cache: shelf::Previews,
    db: Option<Store>,
    // Tests opt into an isolated, disposable studio; JS can never choose a path.
    scratch: Option<tempfile::TempDir>,
    // Non-Windows fallback for session-only credentials; unused when DPAPI persists them.
    session_secrets: HashMap<String, String>,
}

impl Workspace {
    fn data_root(&self) -> io::Result<PathBuf> {
        match &self.scratch {
            Some(tmp) => Ok(tmp.path().to_path_buf()),
            None => LocalStore::default_root().ok_or_else(|| Error::other("找不到本地数据目录")),
        }
    }

    fn store(&mut self) -> io::Result<&mut Store> {
        if self.db.is_none() {
            self.db = Some(match &self.scratch {
                Some(tmp) => Store::open(&tmp.path().join("projects/storyboard.sqlite"))?,
                None => Store::local()?,
            });
        }
        self.db.as_mut().ok_or_else(|| Error::other("工作区未打开"))
    }

    fn snapshot(&mut self) -> io::Result<Draft> {
        self.store()?.prompt_snapshot().map(Into::into)
    }

    fn changes(&mut self, after: &str) -> io::Result<Option<Delta>> {
        let after = revision(after)?;
        let db = self.store()?;
        // Keep idle polls to the indexed version query.
        if !db.changed(after)? {
            return Ok(None);
        }
        let page = db.prompt_changes(after)?;
        Ok(Some(Delta {
            snapshot: page.snapshot.into(),
            next_version: page.next_version.to_string(),
            has_more: page.has_more,
            reset: page.reset,
            origin: page.events.last().map(|event| {
                match event.origin {
                    Origin::Gui => "gui",
                    Origin::Cli => "cli",
                    Origin::Agent => "agent",
                    Origin::Mcp => "mcp",
                }
                .to_owned()
            }),
        }))
    }

    fn patch(&mut self, edit: Edit) -> io::Result<Draft> {
        self.commit_edit(edit,Access::Editor)
    }

    fn commit_edit(&mut self,edit:Edit,access:Access)->io::Result<Draft>{
        access.commit(self.store()?,Mutation::Patch(PromptPatch {
                    expected_version: revision(&edit.expected_version)?,
                    positive: edit.positive,
                    negative: edit.negative,
                })).map(Into::into)
    }

    fn undo(&mut self, expected: &str, target: &str) -> io::Result<Draft> {
        Access::Editor.commit(self.store()?,Mutation::Undo{expected:revision(expected)?,target:revision(target)?})
            .map(Into::into)
    }

    fn write_brief(&mut self, expected: &str, model: &str, brief: &str) -> io::Result<Draft> {
        apply_local_brief(self.store()?, profile(model)?, revision(expected)?, brief)
            .map(Into::into)
    }
}

fn profile(model: &str) -> io::Result<PromptModel> {
    match model {
        "novelai" => Ok(PromptModel::NovelAi),
        "anima" => Ok(PromptModel::Anima),
        "natural" => Ok(PromptModel::Natural),
        _ => Err(Error::new(ErrorKind::InvalidInput, "未知的写词格式")),
    }
}

fn message(err: Error) -> String {
    match err.kind() {
        ErrorKind::WouldBlock => "版本已变更，请核对后重试".into(),
        ErrorKind::InvalidInput => err.to_string(),
        _ => "本地工作区读写失败，请检查文件权限和可用空间".into(),
    }
}

/// A single portable/local Core connection. All work executes off the UI thread.
#[class]
#[derive(Default)]
pub struct Studio {
    agent: Arc<Mutex<assistant::Session>>,
    workspace: Arc<Mutex<Workspace>>,
}

async fn run<T: Send + 'static>(
    this: Instance<Studio>,
    f: impl FnOnce(&mut Workspace) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let workspace = this.with(|studio| studio.workspace.clone());
    blocking(move || {
        let mut workspace = workspace
            .lock()
            .map_err(|_| String::from("请重新打开工作区"))?;
        f(&mut workspace).map_err(message)
    })
    .await
    .map_err(|_| String::from("工作区任务中断"))?
}

#[class]
impl Studio {
    /// Connect lazily to the same local data root as the desktop and CLI.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empty disposable database for the test host. Never opens the user's profile.
    pub fn scratch() -> Result<Studio, String> {
        Ok(Self {
            agent: Default::default(),
            workspace: Arc::new(Mutex::new(Workspace {
                db: None,
                scratch: Some(tempfile::tempdir().map_err(message)?),
                ..Default::default()
            })),
        })
    }

    /// Only the host environment can opt the app into a disposable sample.
    pub fn offline_sample_enabled() -> bool {
        std::env::var_os("HUIGE_OFFLINE_SAMPLE").is_some_and(|value| value == "1")
    }

    /// Explicit test chart, only on an isolated scratch studio. No model runs.
    pub async fn sample_chart(
        this: Instance<Self>,
        expected: String,
        model: String,
    ) -> Result<Card, String> {
        run(this, move |ws| ws.sample_chart(&expected, &model)).await
    }

    /// Typed Core layer commands. Only managed gallery identifiers are accepted.
    pub async fn layer_command(this:Instance<Self>, command:String)->Result<String,String>{
        run(this,move|ws|banana::local(ws,&command)).await
    }

    /// Freeze local inputs and release the workspace mutex before network I/O.
    pub async fn layer_generate(this:Instance<Self>, command:String)->Result<String,String>{
        let (root,secrets)=run(this,|ws|{
            if ws.scratch.is_some(){return Err(Error::new(ErrorKind::InvalidInput,"测试工作区禁止联网"))}
            Ok((ws.data_root()?,ws.session_secrets.clone()))
        }).await?;
        blocking(move||banana::generate(Origin::Gui,root,secrets,&command).map_err(message)).await
            .map_err(|_|"任务中断，请核对调用记录".to_owned())?
    }

    /// Display provider-specific local budget policy without a key.
    pub fn image_offer(provider: String) -> LiveImageOffer {
        live_image::offer(&provider)
    }

    /// Configure manual generation without changing Agent permissions.
    pub async fn confirm_generation(this: Instance<Self>, enabled: bool) -> Result<ApiSettingsSnapshot, String> {
        run(this, move |ws| {
            let root=ws.data_root()?;
            api_config::set_confirmation(&root,enabled)?;
            Ok(api_config::snapshot(&root,&ws.session_secrets))
        }).await
    }

    /// Return a local file URI for the same checked import path as Explorer drops.
    pub async fn choose_reference(this: Instance<Self>) -> Result<String, String> {
        let _ = this;
        blocking(shelf::choose_reference).await.map_err(|_| "无法打开图片选择窗口".to_string())?
    }

    /// Select a directory without reading its contents into JavaScript.
    pub async fn choose_directory(this: Instance<Self>) -> Result<String, String> {
        let _ = this;
        blocking(choose_directory).await.map_err(|_| "无法选择目录".to_string())?
    }

    /// Stage a copy for the next exclusive startup, or cancel it with an empty path.
    pub async fn move_data(this: Instance<Self>, target: String) -> Result<ApiSettingsSnapshot, String> {
        run(this, move |ws| {
            if ws.scratch.is_some() {return Err(Error::new(ErrorKind::InvalidInput,"临时工作区不可迁移"))}
            let root=ws.data_root()?;
            huige_core::storage::request_move(&root,target.trim())?;
            Ok(api_config::snapshot(&root,&ws.session_secrets))
        }).await
    }

    /// Open the active data folder only.
    pub async fn open_data(this: Instance<Self>) -> Result<(), String> {
        run(this, |ws| {
            let root=ws.data_root()?;
            #[cfg(windows)]
            std::process::Command::new("explorer.exe").arg(root).spawn()?;
            Ok(())
        }).await
    }

    /// Read local API status and non-secret settings for all image and chat services.
    pub async fn api_settings(this: Instance<Self>) -> Result<ApiSettingsSnapshot, String> {
        run(this, |ws| {
            let root = ws.data_root()?;
            Ok(api_config::snapshot(&root, &ws.session_secrets))
        })
        .await
    }

    /// Test a configured endpoint or read its model catalog without saving the draft.
    pub async fn probe_api(
        this: Instance<Self>, provider: String, base: String, draft: String, list: bool,
    ) -> Result<ApiProbe, String> {
        let (service, key, base) = run(this, move |ws| {
            if ws.scratch.is_some() {
                return Err(Error::new(ErrorKind::InvalidInput, "测试工作区禁止联网"));
            }
            let (service, key) = api_config::probe_key(&ws.data_root()?, &ws.session_secrets, &provider, &base, &draft)?;
            Ok((service, key, base))
        }).await?;
        // The network wait must not hold the project's mutex.
        blocking(move || {
            let start = std::time::Instant::now();
            let report = huige_provider::diagnostics::inspect(service, &base, &key, list)
                .map_err(|e| e.to_string())?;
            Ok(ApiProbe { message: report.message, models: report.models,
                elapsed_ms: start.elapsed().as_millis().min(u32::MAX as u128) as u32 })
        }).await.map_err(|_| "连接检查中断".to_string())?
    }

    /// Validate and save one official image provider's local budget and encrypted API key.
    pub async fn save_image_api(
        this: Instance<Self>,
        input: ImageApiSave,
    ) -> Result<ApiSettingsSnapshot, String> {
        run(this, move |ws| {
            let root = ws.data_root()?;
            api_config::save_image(&root, &mut ws.session_secrets, input)
        })
        .await
    }

    /// Remove saved local settings and encrypted key for one image provider.
    pub async fn clear_image_api(
        this: Instance<Self>,
        provider: String,
    ) -> Result<ApiSettingsSnapshot, String> {
        run(this, move |ws| {
            let root = ws.data_root()?;
            api_config::clear_image(&root, &mut ws.session_secrets, &provider)
        })
        .await
    }

    /// Validate and save OpenAI-compatible chat endpoint, model, and encrypted API key.
    pub async fn save_chat_api(
        this: Instance<Self>,
        input: ChatApiSave,
    ) -> Result<ApiSettingsSnapshot, String> {
        run(this, move |ws| {
            let root = ws.data_root()?;
            api_config::save_chat(&root, &mut ws.session_secrets, input)
        })
        .await
    }

    /// Remove saved local chat API route and encrypted key.
    pub async fn clear_chat_api(this: Instance<Self>) -> Result<ApiSettingsSnapshot, String> {
        run(this, |ws| {
            let root = ws.data_root()?;
            api_config::clear_chat(&root, &mut ws.session_secrets)
        })
        .await
    }

    /// Read digests of selected managed assets before the user confirms upload.
    pub async fn image_input_versions(this: Instance<Self>, ids: Vec<String>) -> Result<Vec<String>, String> {
        live_image::input_versions(this, ids).await
    }

    /// Provider explicitly granted for this process.
    pub fn direct_provider() -> Option<String> {
        live_image::assistant_grant().map(|g| g.provider)
    }

    /// Generate using only a saved prompt and the host grant.
    pub async fn direct_image(this: Instance<Self>, version: String, provider: String) -> Result<LiveImageResult, String> {
        let workspace = this.with(|studio| studio.workspace.clone());
        blocking(move || {
            let grant = live_image::assistant_grant().filter(|g| g.provider == provider)
                .ok_or_else(|| "没有当前服务的直出授权".to_string())?;
            let root = {
                let ws = workspace.lock().map_err(|_| "工作区不可用")?;
                if ws.scratch.is_some() { return Err("测试工作区禁止外发".to_string()); }
                ws.data_root().map_err(|_| "项目不可用")?
            };
            live_image::direct(&root, revision(&version).map_err(|_| "版本错误")?, &grant, "assistant")
                .map_err(|_| "请核对提示词、授权、预算和调用记录，请勿重复发送".to_string())
        }).await.map_err(|_| "请核对任务记录".to_string())?
    }

    /// Apply a confirmed, versioned note to the selected panel.
    pub async fn approve_panel_note(this: Instance<Self>, draft: String) -> Result<(), String> {
        run(this, move |ws| {
            use huige_core::agent_tools::studio::{apply_panel_note, selected_comic_observation, studio_read_call};
            if ws.scratch.is_some() { return Err(Error::other("请打开本地项目")); }
            let root = ws.data_root()?;
            let panel = studio_read_call(&root, "huige_read_selected_comic_panel", &serde_json::json!({}))?;
            let seen = selected_comic_observation(&panel).ok_or_else(|| Error::other("请先选中分镜"))?;
            apply_panel_note(&root, &seen, &serde_json::from_str(&draft)?, Origin::Agent)?;
            Ok(())
        }).await
    }

    /// Commit a user-confirmed asset mark from the built-in assistant.
    pub async fn approve_agent_asset_mark(this: Instance<Self>, draft: String) -> Result<(), String> {
        run(this, move |ws| {
            if ws.scratch.is_some() {
                return Err(Error::new(ErrorKind::InvalidInput, "Asset mark is not available in sample mode"));
            }
            let args = serde_json::from_str(&draft).map_err(Error::other)?;
            huige_core::agent_tools::studio::apply_asset_mark(&ws.data_root()?, args, Origin::Agent)?;
            Ok(())
        }).await
    }

    /// Read a pending MCP request for exactly this saved prompt revision.
    pub async fn pending_agent_image_review(this: Instance<Self>, version: String) -> Result<Option<String>, String> {
        run(this, move |ws| {
            if ws.scratch.is_some() { return Ok(None); }
            let expected = revision(&version)?;
            Ok(huige_core::agent_tools::image_review::pending(&ws.data_root()?, expected)?
                .map(|r| r.operation_id))
        }).await
    }

    /// Claim or dismiss one pending MCP review. It does not dispatch.
    pub async fn close_agent_image_review(this: Instance<Self>, id: String, version: String, approve: bool) -> Result<(), String> {
        run(this, move |ws| {
            if ws.scratch.is_some() { return Err(Error::new(ErrorKind::InvalidInput,"Review is not available in sample mode")); }
            huige_core::agent_tools::image_review::close(&ws.data_root()?, &id, revision(&version)?, approve)
        }).await
    }

    /// Submit one explicitly confirmed operation from the native desktop host.
    pub async fn generate_image(this: Instance<Self>, request: LiveImageEdit) -> Result<LiveImageResult, String> {
        live_image::generate(this, request).await
    }

    /// List only outputs whose encoded bytes were already staged locally.
    pub async fn pending_image_saves(this: Instance<Self>) -> Result<Vec<String>, String> {
        run(this, |ws| live_image::pending(ws.store()?)).await
    }

    /// Retry local publication only. This cannot contact a provider.
    pub async fn resume_image_save(this: Instance<Self>, operation_id: String) -> Result<LiveImageResult, String> {
        live_image::resume(this, operation_id).await
    }

    /// Read a previous generated asset's committed parameters without dispatch.
    pub async fn image_history(this: Instance<Self>, asset_id: String) -> Result<Option<LiveImageHistory>, String> {
        run(this, move |ws| live_image::history(ws.store()?, &asset_id)).await
    }

    /// Search the shared local standard tag library. Never uses the network.
    pub async fn search_tags(this: Instance<Self>, query: String, category: String) -> Result<Vec<TagHit>, String> {
        run(this, move |ws| ws.search_tags(&query, &category)).await
    }

    /// Tokenize once in Core. Offsets use JS UTF-16 code units.
    pub fn prompt_tokens(raw: String) -> Vec<f64> {
        let tokens=huige_core::prompt_tokens::tokens(&raw);
        let mut spans=Vec::with_capacity(tokens.len()*6);
        for t in tokens {
            let prefix=t.raw.find(t.core).unwrap_or(0);
            let start=t.start+t.raw[..prefix].encode_utf16().count();
            spans.extend([t.start as f64,(t.start+t.raw.encode_utf16().count()) as f64,
                start as f64,(start+t.core.encode_utf16().count()) as f64,t.weight,if t.is_artist {1.}else{0.}]);
        }
        spans
    }

    /// Current prompt and opaque global revision, without unrelated project data.
    pub async fn snapshot(this: Instance<Self>) -> Result<Draft, String> {
        run(this, Workspace::snapshot).await
    }

    /// Poll after a decimal cursor. Null means no committed change.
    pub async fn changes(this: Instance<Self>, after: String) -> Result<Option<Delta>, String> {
        run(this, move |ws| ws.changes(&after)).await
    }

    /// Compare-and-set manual edits. An absent field is not changed.
    pub async fn patch(this: Instance<Self>, edit: Edit) -> Result<Draft, String> {
        run(this, move |ws| ws.patch(edit)).await
    }

    /// Only invoked by the host after the user accepts a bound project proposal.
    pub async fn approve_agent(this:Instance<Self>,edit:Edit,target:Option<String>)->Result<Draft,String>{
        run(this,move |ws|{
            if let Some(id)=target {
                return Access::ApprovedAssistant.commit(ws.store()?,Mutation::Undo{
                    expected:revision(&edit.expected_version)?,target:revision(&id)?
                }).map(Into::into)
            }
            ws.commit_edit(edit,Access::ApprovedAssistant)
        }).await
    }

    /// Undo exactly the top prompt change, refusing stale or unrelated targets.
    pub async fn undo(
        this: Instance<Self>,
        expected: String,
        target: String,
    ) -> Result<Draft, String> {
        run(this, move |ws| ws.undo(&expected, &target)).await
    }

    /// Offline structured brief only. This method cannot submit an image job.
    pub async fn write_brief(
        this: Instance<Self>,
        expected: String,
        model: String,
        brief: String,
    ) -> Result<Draft, String> {
        run(this, move |ws| ws.write_brief(&expected, &model, &brief)).await
    }

    /// Read the current scene and selected panel, not the demo dialogue book.
    pub async fn comic_snapshot(this: Instance<Self>) -> Result<ComicState, String> {
        run(this, Workspace::comic_snapshot).await
    }

    pub async fn comic_changes(this: Instance<Self>, after: String) -> Result<Option<ComicState>, String> {
        run(this, move |ws| ws.comic_changes(&after)).await
    }

    pub async fn comic_edit(this: Instance<Self>, edit: ComicMutation) -> Result<ComicState, String> {
        run(this, move |ws| ws.comic_edit(edit)).await
    }

    /// Read at most twelve bundled artist presets without waiting on project I/O.
    pub fn style_page(section: String, search: String, offset: u32) -> Result<Shelf, String> {
        shelf::style_page(&section, &search, offset as usize).map_err(message)
    }

    /// Copy one dropped local image to managed materials without uploading.
    pub async fn import_reference(this: Instance<Self>, uri: String) -> Result<Card, String> {
        run(this, move |ws| ws.import_reference(&uri)).await
    }

    /// Run the scoped illustration agent without holding the workspace lock.
    pub async fn ask_agent(this: Instance<Self>, task: AgentTask) -> Result<AgentReply, String> {
        assistant::ask(this, task).await
    }

    /// Cancel pending tools and forget this local conversation.
    pub fn reset_agent(&self) {
        if let Ok(mut session) = self.agent.lock() { session.reset(); }
    }

    /// Return only new tool steps after the number already displayed.
    pub fn agent_progress(&self, after: u32) -> Vec<String> {
        self.agent.lock().map(|s| s.progress(after as usize)).unwrap_or_default()
    }

    /// Record whether a proposal was accepted.
    pub fn agent_outcome(&self, applied: bool) {
        if let Ok(mut session) = self.agent.lock() { session.outcome(applied); }
    }

    /// Local generation and assistant history. No credentials or original bytes.
    pub async fn activity(this: Instance<Self>) -> Result<String,String>{
        run(this,|ws|{
            let db=huige_core::sync::activity::Activity::open(&ws.data_root()?)?;
            Ok(db.indexed_snapshot(ws.store()?)?.to_string())
        }).await
    }

    /// Save a versioned rating and favourite for a published work.
    pub async fn rate_work(this: Instance<Self>,asset:String,fav:bool,stars:u32,version:String)->Result<String,String>{
        run(this,move |ws|{
            let mut db=huige_core::sync::activity::Activity::open(&ws.data_root()?)?;
            Ok(db.mark(ws.store()?,&asset,fav,stars,revision(&version)?,"gui")?.to_string())
        }).await
    }

    /// Resolve the selected original for native image decoding without copying pixels into JS.
    pub async fn canvas_original(this: Instance<Self>, asset: String) -> Result<CanvasOriginal, String> {
        run(this, move |ws| ws.canvas_original(&asset)).await
    }

    /// Load one managed preview only when a page is shown.
    pub async fn work_preview(this:Instance<Self>,asset:String)->Result<Card,String>{
        run(this,move |ws|{
            let gallery=huige_core::gallery::Gallery::new(ws.data_root()?);
            let item=gallery.managed_item(&asset)?;
            Ok(Card{title:item.name,asset_id:Some(asset),thumbnail:ws.preview_cache.preview(&item.thumbnail),
                detail:format!("{} × {}",item.width,item.height)})
        }).await
    }

    /// Read a page of storyboard, artist-presets or gallery metadata.
    pub async fn shelf(
        this: Instance<Self>,
        section: String,
        search: String,
        offset: u32,
        force: bool,
    ) -> Result<Shelf, String> {
        run(this, move |ws| {
            if force {
                ws.shelf_cache=Default::default();
                ws.preview_cache=Default::default();
            }
            ws.shelf(&section, &search, offset as usize)
        }).await
    }
}

#[cfg(windows)]
fn choose_directory()->Result<String,String> {
    use windows_sys::Win32::{System::Com::*,UI::Shell::*};
    // SAFETY: the picker runs on this worker in its own STA. Buffers are
    // MAX_PATH wide characters and the shell allocation is released here.
    unsafe {
        if CoInitializeEx(std::ptr::null(),COINIT_APARTMENTTHREADED as u32)<0 {return Err("请手动填写路径".into())}
        let mut name=[0u16;260];
        let mut path=[0u16;260];
        let title:Vec<u16>="选择新的空数据目录".encode_utf16().chain([0]).collect();
        let info=BROWSEINFOW {pszDisplayName:name.as_mut_ptr(),lpszTitle:title.as_ptr(),
            ulFlags:BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE, ..Default::default()};
        let item=SHBrowseForFolderW(&info);
        let result=if item.is_null(){Ok(String::new())}else{
            let ok=SHGetPathFromIDListW(item,path.as_mut_ptr());
            CoTaskMemFree(item.cast());
            if ok==0 {Err("请手动填写路径".into())} else {
                Ok(String::from_utf16_lossy(&path[..path.iter().position(|x|*x==0).unwrap_or(path.len())]))
            }
        };
        CoUninitialize();
        result
    }
}
#[cfg(not(windows))]
fn choose_directory()->Result<String,String> {Err("请手动填写路径".into())}

#[cfg(test)]
mod tests;
