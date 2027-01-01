//! Members of the server, connected or not: the lists read by pages, offline members and bans (F584), the announcement that they
//! changed, and when each member was last seen (F586).

mod bans;
pub(crate) mod last_seen;
mod offline;
mod page;
mod traces;

use disvoice_protocol::{ErrorCode, MemberEvent, MemberRequest, RequestId, ServerMessage};

pub(crate) use offline::KnownMember;
pub(crate) use traces::{Reader, TraceReader, acquaintance_now};

use crate::hub::{HubClosed, HubHandle, MembersNews, Scope};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::members::{authorize_bans, authorize_members};

/// Handles a request on the members, judged by what the caller may do now: who
/// lost the right no longer lists anyone. The answer goes to their session
/// alone, after the `ack`.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: MemberRequest,
) -> Result<(), ErrorCode> {
    let by = caller.user_id;
    let event = match request {
        MemberRequest::FetchOfflineMembers {
            query,
            filter,
            after,
        } => {
            context.judge(by, authorize_members).await?;
            offline::fetch(context, by, request_id, (query, filter), after).await?
        }
        MemberRequest::FetchBans { query, after } => {
            context.judge(by, authorize_bans).await?;
            bans::fetch(context, request_id, (query, after)).await?
        }
    };
    let message = ServerMessage::Members(event);
    let answered = context.hub.answer(caller.session(), message).await;
    answered.map_err(internal)
}

/// `members_changed` to those who list them, for whom this changed something:
/// just written. Whether the member is there or not, invisible or not, changes
/// nothing to it (F586).
pub(crate) async fn changed(context: &Context, news: MembersNews) -> Result<(), ErrorCode> {
    announce(&context.hub, news).await.map_err(internal)
}

async fn announce(hub: &HubHandle, news: MembersNews) -> Result<(), HubClosed> {
    let message = ServerMessage::Members(MemberEvent::MembersChanged);
    hub.broadcast(Scope::Members(news), message).await
}
