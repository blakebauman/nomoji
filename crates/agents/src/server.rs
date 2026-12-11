//! The tools over MCP, for other programs on this computer.

use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::{Builder, Runtime};

use crate::{INSTRUCTIONS, Toolbox};

/// Says which agent a token belongs to.
pub type Authenticate = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Serves MCP at `/mcp` until it is dropped.
pub struct Server {
    port: u16,
    runtime: Option<Runtime>,
}

/// The path that serves MCP.
pub const PATH: &str = "/mcp";
/// How long a connection may take to say what it wants.
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
/// How many tools can run at once.
const THREADS: usize = 16;

impl Server {
    /// Listens on `port`, or if that is taken, on another.
    pub fn start(toolbox: Arc<Toolbox>, port: u16, authenticate: Authenticate) -> io::Result<Self> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(THREADS)
            .thread_name("mcp")
            .enable_all()
            .build()?;
        // Only this computer can reach this address.
        let listener = match std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            Err(_) if port != 0 => std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)),
            result => result,
        }?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        // This may be on a thread of another runtime, which must not be blocked.
        let listener = {
            let _in_runtime = runtime.enter();
            TcpListener::from_std(listener)?
        };
        runtime.spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        tokio::spawn(serve(stream, toolbox.clone(), authenticate.clone()));
                    }
                    // Such as having too many files open.
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
        });
        Ok(Self { port, runtime: Some(runtime) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // A tool may be waiting for what whoever drops this holds.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

type Body = http_body_util::combinators::BoxBody<Bytes, Infallible>;

async fn serve(stream: TcpStream, toolbox: Arc<Toolbox>, authenticate: Authenticate) {
    let service = service_fn(move |request| {
        let (toolbox, authenticate) = (toolbox.clone(), authenticate.clone());
        async move { Ok::<_, Infallible>(respond(request, toolbox, &authenticate).await) }
    });
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT)
        .serve_connection(TokioIo::new(stream), service);
    // Whoever it was has gone.
    let _ = connection.await;
}

async fn respond(
    request: Request<Incoming>,
    toolbox: Arc<Toolbox>,
    authenticate: &Authenticate,
) -> Response<Body> {
    if request.uri().path() != PATH {
        return refuse(StatusCode::NOT_FOUND, "Not found");
    }
    let token = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim());
    let Some(agent) = token.and_then(|token| authenticate(token)) else {
        let mut response = refuse(StatusCode::UNAUTHORIZED, "This needs an agent's token");
        let scheme = hyper::header::HeaderValue::from_static("Bearer");
        response.headers_mut().insert(WWW_AUTHENTICATE, scheme);
        return response;
    };
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        // No web page may use this, whatever it calls itself. The default checks `Host`.
        .enforce_origin_validation();
    let handler = Handler { toolbox, agent };
    StreamableHttpService::new(
        move || Ok(handler.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    )
    .handle(request)
    .await
}

fn refuse(status: StatusCode, why: &'static str) -> Response<Body> {
    let mut response = Response::new(Full::new(Bytes::from_static(why.as_bytes())).boxed());
    *response.status_mut() = status;
    response
}

/// Answers one agent.
#[derive(Clone)]
struct Handler {
    toolbox: Arc<Toolbox>,
    agent: String,
}

impl ServerHandler for Handler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new("nomoji", env!("CARGO_PKG_VERSION")).with_title("NOMOJI"),
            )
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let Self { toolbox, agent } = self.clone();
        // This looks in the vault, which may be busy.
        let all = tokio::task::spawn_blocking(move || toolbox.tools_for(&agent))
            .await
            .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
        let all = all.into_iter().map(|tool| {
            let schema = match tool.arguments {
                Value::Object(schema) => schema,
                _ => serde_json::Map::new(),
            };
            let hints = ToolAnnotations::new()
                .read_only(tool.read_only)
                .destructive(tool.destructive)
                .open_world(false);
            rmcp::model::Tool::new(tool.name, tool.description, Arc::new(schema))
                .with_annotations(hints)
        });
        Ok(ListToolsResult::with_all_items(all.collect()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Self { toolbox, agent } = self.clone();
        let given = Value::Object(request.arguments.unwrap_or_default());
        // Tools wait for the disk, and for people.
        let call = move || toolbox.call(&agent, &request.name, &given);
        let result = tokio::task::spawn_blocking(call)
            .await
            .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
        Ok(match result {
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            // Agents can act on these, so they are results and not errors of the protocol.
            Err(error) => {
                let value = json!({ "error": error.kind(), "message": error.to_string() });
                CallToolResult::error(vec![ContentBlock::text(value.to_string())])
            }
        }
        .into())
    }
}
