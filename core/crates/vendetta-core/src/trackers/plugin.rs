//! Runs the JavaScript of one plugin in its own QuickJS runtime.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context, Wake};
use std::thread::{self, Thread};
use std::time::Instant;

use futures_channel::{mpsc, oneshot};
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use rquickjs::prelude::{Async, List};
use rquickjs::{AsyncContext, AsyncRuntime, CatchResultExt, Ctx, Function, Module, Object, Promise, Value};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::awaited::is_awaited;
use crate::error::{CoreError, Result};
use crate::log::{LogArea, LogOption, mark_private};
use crate::model::Action;
use crate::net::{HttpRequest, PluginHttpClient};
use crate::trackers::auth::Session;

const MEMORY_LIMIT: usize = 256 << 20;
/// For the custom code of a section, which only builds a list.
const SECTION_SCRIPT_MEMORY_LIMIT: usize = 64 << 20;
const STACK_LIMIT: usize = 1 << 20;
/// The longest time that a plugin may compute without waiting for a request.
const MAX_BUSY_MS: u64 = 5_000;

/// Answers the requests that a section's code sends to the app, as JSON.
pub trait Host: Send + Sync {
    fn handle(&self, request: String) -> Pin<Box<dyn Future<Output = Result<String>> + Send>>;
}

pub struct Plugin {
    /// The plugin's thread ends when this sender is dropped.
    tasks: mpsc::UnboundedSender<Task>,
    busy_timer: BusyTimer,
    host_errors: HostErrors,
    /// Whether this is the user's own code for a section, which may contain buttons that are reserved for the app.
    is_custom_section: bool,
    pub session: Option<Arc<Session>>,
}

/// A task for the plugin's thread. JavaScript values must never leave that thread: a cancelled call is dropped on whatever thread the app is
/// on, and would free them there while the plugin runs.
type Task = Box<dyn for<'js> FnOnce(Ctx<'js>) -> Pin<Box<dyn Future<Output = ()> + 'js>> + Send>;

/// Measures how long JavaScript has been running without a pause.
#[derive(Clone)]
struct BusyTimer {
    epoch: Instant,
    last_check_ms: Arc<AtomicU64>,
    busy_ms: Arc<AtomicU64>,
}
impl BusyTimer {
    /// The runtime checks the time far more often than this. A longer step means that the system had suspended the app.
    const LONGEST_STEP_MS: u64 = 100;

    fn reset(&self) {
        self.last_check_ms.store(self.now(), Ordering::Relaxed);
        self.busy_ms.store(0, Ordering::Relaxed);
    }
    /// Resets the time when the limit is exceeded, because only the current job is stopped. The jobs after it belong to other calls.
    fn is_exceeded(&self) -> bool {
        let now = self.now();
        let step = now.saturating_sub(self.last_check_ms.swap(now, Ordering::Relaxed)).min(Self::LONGEST_STEP_MS);
        let is_exceeded = self.busy_ms.fetch_add(step, Ordering::Relaxed) + step > MAX_BUSY_MS;
        if is_exceeded {
            self.reset();
        }
        is_exceeded
    }
    fn now(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }
}

/// Counts what is still running, to find calls that can never finish.
#[derive(Clone, Default)]
struct PendingCalls {
    /// The inner `Arc` is cloned for every request to the app that is on its way.
    requests: Arc<Arc<()>>,
    /// One sender for each call to the plugin. Dropping it cancels the call.
    calls: Arc<Mutex<Vec<oneshot::Sender<()>>>>,
}
impl PendingCalls {
    /// Called when there is no job left to run. If no request is on its way either, the remaining calls wait for a promise that will never
    /// resolve or for a job that was stopped, so they are cancelled.
    fn cancel_if_stuck(&self) {
        let mut calls = self.calls.lock().unwrap();
        calls.retain(|c| !c.is_canceled());
        if Arc::strong_count(&*self.requests) == 1 {
            calls.clear();
        }
    }
}

/// Errors of the app's own functions that a plugin called. JavaScript only gets their number, so that an error thrown by a plugin can't
/// pretend to be a site check, whose page would be shown to the user, or an expired login.
#[derive(Clone, Default)]
struct HostErrors(Arc<Mutex<(u64, VecDeque<CoreError>)>>);
impl HostErrors {
    /// More than the number of errors that can be on their way at the same time.
    const MAX_STORED: usize = 1000;

    /// Stores the error and returns what JavaScript needs for its `HostError`.
    fn store(&self, error: CoreError) -> serde_json::Value {
        let mut stored = self.0.lock().unwrap();
        let reference = serde_json::json!({ "number": stored.0, "error": error });
        stored.0 += 1;
        stored.1.push_front(error);
        stored.1.truncate(Self::MAX_STORED);
        reference
    }
    fn get(&self, number: u64) -> Option<CoreError> {
        let stored = self.0.lock().unwrap();
        let index = stored.0.checked_sub(number)?.checked_sub(1)?;
        stored.1.get(index as usize).cloned()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub app_version: String,
    pub locale: String,
    pub settings: PluginSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSettings {
    pub mature_content: bool,
    /// Whether plugins should leave out the groups that released a chapter.
    pub hides_groups: bool,
    /// The values of the settings in the tracker's manifest, by id.
    pub own: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchOptions {
    url: String,
    method: String,
    headers: std::collections::HashMap<String, String>,
    body: Option<String>,
    cache_seconds: u32,
    can_wait: bool,
    is_awaited: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Outcome<T> {
    Value(T),
    /// The number of an error in `HostErrors`.
    #[serde(rename = "failed")]
    HostError(u64),
    #[serde(rename = "threw")]
    Exception(String),
}

impl Plugin {
    /// `name` labels the plugin's thread in debuggers and crash reports.
    pub async fn load(name: &str, source: String, net: Arc<PluginHttpClient>, host: Option<Arc<dyn Host>>) -> Result<Self> {
        let is_custom_section = host.is_some();
        let session = net.session.clone();
        let busy_timer = BusyTimer { epoch: Instant::now(), last_check_ms: Arc::default(), busy_ms: Arc::default() };
        let (host_errors, pending_calls) = (HostErrors::default(), PendingCalls::default());
        let (tasks, task_receiver) = mpsc::unbounded();
        let (thread_timer, thread_calls) = (busy_timer.clone(), pending_calls.clone());
        thread::Builder::new().name(name.into()).stack_size(4 << 20).spawn(move || run_event_loop(task_receiver, thread_timer, thread_calls, is_custom_section))?;
        let plugin = Self { tasks, busy_timer: busy_timer.clone(), host_errors: host_errors.clone(), is_custom_section, session };
        plugin.run(async move |ctx: Ctx<'_>| start(ctx, source, net, host, (busy_timer, host_errors, pending_calls)).await).await?;
        Ok(plugin)
    }

    /// Whether the plugin's thread has ended, which only happens after a bug in the app.
    pub fn has_ended(&self) -> bool {
        self.tasks.is_closed()
    }

    /// Calls an exported function such as `section` or `search.query` with JSON arguments.
    pub async fn call<T: DeserializeOwned>(
        &self,
        path: &'static str,
        args: impl Serialize,
        environment: &Environment,
    ) -> Result<T> {
        let args = serde_json::to_string(&args).map_err(CoreError::internal)?;
        let environment = serde_json::to_string(environment).map_err(CoreError::internal)?;
        // The plugin's thread doesn't know who called it.
        let (busy_timer, is_awaited) = (self.busy_timer.clone(), is_awaited());
        let text = self.run(async move |ctx: Ctx<'_>| {
            busy_timer.reset();
            let globals = ctx.globals();
            let call: Function = globals.get("__call")?;
            let plugin: Value = globals.get("__plugin")?;
            let promise: Promise = call.call((plugin, path, args, environment, is_awaited))?;
            promise.into_future::<String>().await
        })
        .await?;
        if !self.is_custom_section && Action::APP_ONLY.iter().any(|name| text.contains(&format!("\"type\":\"{name}\""))) {
            return Err(CoreError::plugin(format!("The plugin's {path} has a button that only the app can have")));
        }
        match serde_json::from_str(&text) {
            Ok(Outcome::Value(v)) => Ok(v),
            Ok(Outcome::HostError(number)) => Err(self.host_errors.get(number).unwrap_or_else(|| CoreError::plugin("The plugin failed"))),
            Ok(Outcome::Exception(reason)) => Err(CoreError::plugin(reason)),
            Err(e) => Err(CoreError::plugin(format!("The plugin's {path} returned something unexpected: {e}"))),
        }
    }
    /// Runs `f` on the plugin's thread and turns JavaScript exceptions into errors.
    async fn run<F, T>(&self, f: F) -> Result<T>
    where
        F: for<'js> AsyncFnOnce(Ctx<'js>) -> rquickjs::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let (mut sender, receiver) = oneshot::channel();
        let task: Task = Box::new(move |ctx| {
            Box::pin(async move {
                let result = async { f(ctx.clone()).await.catch(&ctx).map_err(CoreError::plugin) };
                // The caller may be gone, for example because a screen was closed.
                let result = match select(pin!(result), sender.cancellation()).await {
                    Either::Left((result, _)) => result,
                    Either::Right(_) => return,
                };
                let _ = sender.send(result);
            })
        });
        // If the task can't be sent or is cancelled, `sender` is dropped with it, and the call fails.
        let _ = self.tasks.unbounded_send(task);
        receiver.await.unwrap_or_else(|_| Err(CoreError::plugin("The plugin stopped without an answer")))
    }
}

struct ThreadWaker {
    thread: Thread,
    is_woken: AtomicBool,
}
impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.is_woken.store(true, Ordering::SeqCst);
        self.thread.unpark();
    }
}

/// The main loop of the plugin's thread. All polling happens here, so requests continue when the call that started them is cancelled, and no
/// wake-up gets lost with a cancelled caller.
fn run_event_loop(task_receiver: mpsc::UnboundedReceiver<Task>, busy_timer: BusyTimer, pending_calls: PendingCalls, is_custom_section: bool) {
    let thread_waker = Arc::new(ThreadWaker { thread: thread::current(), is_woken: AtomicBool::new(true) });
    let waker = thread_waker.clone().into();
    let calls = pending_calls.calls.clone();
    let mut event_loop = pin!(async move {
        let runtime = AsyncRuntime::new()?;
        runtime.set_memory_limit(if is_custom_section { SECTION_SCRIPT_MEMORY_LIMIT } else { MEMORY_LIMIT }).await;
        runtime.set_max_stack_size(STACK_LIMIT).await;
        runtime.set_interrupt_handler(Some(Box::new(move || busy_timer.is_exceeded()))).await;
        let context = AsyncContext::full(&runtime).await?;
        // If the thread panics, this receiver is dropped before the calls are. A caller that sees the error can then start the plugin again.
        let mut task_receiver = task_receiver;
        // One failed job, such as a stopped endless loop, must not end the plugin.
        while context.async_with(async |ctx| {
            // The function doesn't exist before the plugin has started.
            if let Ok(forget_unfinished) = ctx.globals().get::<_, Function>("__forgetUnfinished") {
                let _ = forget_unfinished.call::<_, ()>(());
            }
            while let Some(task) = task_receiver.next().await {
                let (cancel_sender, cancelled) = oneshot::channel();
                calls.lock().unwrap().push(cancel_sender);
                let task = task(ctx.clone());
                ctx.spawn(async move { drop(select(task, cancelled).await) });
            }
        }).await.is_err() {}
        rquickjs::Result::Ok(())
    });
    loop {
        while !thread_waker.is_woken.swap(false, Ordering::SeqCst) {
            thread::park();
        }
        if event_loop.as_mut().poll(&mut Context::from_waker(&waker)).is_ready() {
            return;
        }
        if !thread_waker.is_woken.load(Ordering::SeqCst) {
            pending_calls.cancel_if_stuck();
        }
    }
}

async fn start(ctx: Ctx<'_>, source: String, net: Arc<PluginHttpClient>, host: Option<Arc<dyn Host>>, (busy_timer, host_errors, pending_calls): (BusyTimer, HostErrors, PendingCalls)) -> rquickjs::Result<()> {
    busy_timer.reset();
    let globals = ctx.globals();
    let (platform, name) = (net.platform.clone(), net.tracker.clone());
    let file_name = if host.is_some() { "code.js" } else { "plugin.js" };
    if let Some(host) = host {
        let (busy_timer, host_errors, pending_calls) = (busy_timer.clone(), host_errors.clone(), pending_calls.clone());
        let handle_request = move |request: String| {
            let (host, busy_timer, host_errors, request_guard) = (host.clone(), busy_timer.clone(), host_errors.clone(), Arc::clone(&*pending_calls.requests));
            async move {
                let _request_guard = request_guard;
                let result = host.handle(request).await;
                busy_timer.reset();
                match result {
                    Ok(text) => List((String::new(), text)),
                    Err(error) => List((host_errors.store(error).to_string(), String::new())),
                }
            }
        };
        globals.set("__ask", Function::new(ctx.clone(), Async(handle_request))?)?;
    }
    globals.set("__log", Function::new(ctx.clone(), move |message: String| {
        platform.log_detail(LogOption::Sources, LogArea::Trackers, || format!("The plugin {name} says: {}", mark_private(&message)));
    })?)?;
    globals.set(
        "__fetch",
        Function::new(
            ctx.clone(),
            Async(move |options: String| {
                let (net, busy_timer, host_errors, request_guard) = (net.clone(), busy_timer.clone(), host_errors.clone(), Arc::clone(&*pending_calls.requests));
                async move {
                    let _request_guard = request_guard;
                    let result = fetch(&net, &options).await;
                    busy_timer.reset();
                    let (meta, body) = match result {
                        Ok((status, headers, body)) => {
                            (serde_json::json!({ "status": status, "headers": headers }), body)
                        }
                        Err(error) => (serde_json::json!({ "failed": host_errors.store(error) }), String::new()),
                    };
                    List((meta.to_string(), body))
                }
            }),
        )?,
    )?;
    ctx.eval::<(), _>(include_str!("prelude.js"))?;
    let (module, evaluated) = Module::declare(ctx.clone(), file_name, source)?.eval()?;
    evaluated.into_future::<()>().await?;
    let plugin: Object = module.namespace()?.get("default")?;
    globals.set("__plugin", plugin)
}

async fn fetch(net: &PluginHttpClient, json: &str) -> Result<(u16, std::collections::HashMap<String, String>, String)> {
    let options: FetchOptions = serde_json::from_str(json).map_err(CoreError::plugin)?;
    let request = HttpRequest {
        method: options.method,
        headers: options.headers,
        body: options.body.map(String::into_bytes),
        uses_cookies: true,
        is_awaited: options.is_awaited,
        ..HttpRequest::get(options.url)
    };
    let response = net.send(request, options.cache_seconds, options.can_wait).await?;
    let body = String::from_utf8(response.body).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    Ok((response.status, response.headers, body))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;
    use crate::tests::Fixture;

    struct SendThreadNameOnDrop(mpsc::Sender<Option<String>>);
    impl Drop for SendThreadNameOnDrop {
        fn drop(&mut self) {
            let _ = self.0.send(thread::current().name().map(str::to_owned));
        }
    }

    /// A call can be dropped on any thread. Its JavaScript values must still be freed on the plugin's thread.
    #[test]
    fn dropped_calls_are_freed_on_the_plugins_thread() {
        futures::executor::block_on(async {
            let fixture = Fixture::new();
            let core = fixture.open();
            core.install_tracker("test".into(), None).await.unwrap();
            let plugin = core.plugin("test").await.unwrap();
            let (sender, receiver) = mpsc::channel();
            let sender = SendThreadNameOnDrop(sender);
            let mut call = Box::pin(plugin.run(async move |_: Ctx<'_>| {
                let _sender = sender;
                std::future::pending::<rquickjs::Result<()>>().await
            }));
            let _ = futures::poll!(&mut call);
            drop(call);
            assert_eq!(receiver.recv_timeout(Duration::from_secs(60)).unwrap().as_deref(), Some("test"));
        });
    }

    /// Phones suspend apps in the background, even while a plugin is running.
    #[test]
    fn time_in_the_background_is_not_busy_time() {
        let mut busy_timer = BusyTimer { epoch: Instant::now(), last_check_ms: Arc::default(), busy_ms: Arc::default() };
        let mut is_exceeded_after = |duration: Duration| {
            busy_timer.epoch -= duration;
            busy_timer.is_exceeded()
        };
        assert!(!is_exceeded_after(Duration::from_secs(60)));
        assert!((0..60).any(|_| is_exceeded_after(Duration::from_millis(100))));
    }
}
