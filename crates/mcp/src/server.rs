//! `disvoice-mcp serve` (F85) : serveur MCP sur l'entrée et la sortie
//! standard. Les outils sont déclarés depuis `ToolSpec` et chaque appel
//! est délégué au moteur d'outils de `client-core`.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, bail};
use disvoice_client_core::admin_tools::{ToolReply, tool_specs};
use disvoice_client_core::{ConnectRequest, IDENTITY_FILE, Identity, KnownServers};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::Value;

use crate::session::Session;

/// Attente maximale de la fermeture de la connexion au serveur Disvoice.
const CLOSE_WAIT: Duration = Duration::from_secs(5);

/// Consignes données au LLM à l'initialisation.
const INSTRUCTIONS: &str = "Administration d'un serveur Disvoice (vocal et chat). \
    Lire la configuration avec read_config, la modifier en TOML, montrer le plan \
    (plan_config) à l'utilisateur, puis appliquer (apply_config). Ne jamais mettre \
    allow_deletions à true sans l'accord explicite de l'utilisateur sur les suppressions.";

/// Lit l'identité et l'empreinte épinglées par `init`, puis sert le
/// protocole MCP jusqu'à la fermeture de l'entrée standard.
pub(crate) fn run(dir: &Path, request: ConnectRequest) -> anyhow::Result<()> {
    if !dir.join(IDENTITY_FILE).exists() {
        bail!(
            "aucune identité dans {} : lancer d'abord `disvoice-mcp init {}`",
            dir.display(),
            request.address
        );
    }
    let (identity, _) = Identity::load_or_create(dir).context("lecture de l'identité")?;
    let known = KnownServers::load(dir).context("lecture des serveurs connus")?;
    if known.pinned(&request.address).is_none() {
        bail!(
            "certificat de {0} non épinglé : lancer d'abord `disvoice-mcp init {0}`",
            request.address
        );
    }
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(serve(identity, known, request))
}

async fn serve(
    identity: Identity,
    known: KnownServers,
    request: ConnectRequest,
) -> anyhow::Result<()> {
    tracing::info!("disvoice-mcp : serveur {}", request.address);
    let (session, task) = Session::start(identity, known, request)?;
    let service = AdminServer { session }
        .serve(rmcp::transport::stdio())
        .await
        .context("initialisation MCP")?;
    let reason = service.waiting().await?;
    tracing::info!("fin de la session MCP : {reason:?}");
    if tokio::time::timeout(CLOSE_WAIT, task).await.is_err() {
        tracing::warn!("connexion au serveur Disvoice non fermée à temps");
    }
    Ok(())
}

/// Gestionnaire MCP : déclare les outils et relaie leurs appels.
struct AdminServer {
    session: Session,
}

impl ServerHandler for AdminServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "disvoice-mcp",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = tool_specs()
            .into_iter()
            .map(|spec| Tool::new(spec.name.as_str(), spec.description, spec.input_schema))
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let arguments = request.arguments.map_or(Value::Null, Value::Object);
        let reply = self
            .session
            .call(request.name.into_owned(), arguments)
            .await;
        let content = vec![ContentBlock::text(reply.text())];
        let result = match reply {
            ToolReply::Done(_) => CallToolResult::success(content),
            ToolReply::Refused(_) => CallToolResult::error(content),
        };
        Ok(result.into())
    }
}
