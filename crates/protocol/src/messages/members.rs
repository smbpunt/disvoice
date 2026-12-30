//! Messages added by protocol 16: the members of the server that are not
//! connected and the bans, for the admins (F584, F586).

use serde::{Deserialize, Serialize};

use crate::types::direct_members::MemberQuery;
use crate::types::members::{BanCursor, BanPage, OfflineCursor, OfflineMembers};
use crate::types::model::HistoryState;
use crate::types::profile::MemberCount;
use crate::types::values::RequestId;

/// Request of protocol 16, reserved to the admins, tagged by the `type`
/// field; carried by `ClientMessage::Members`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MemberRequest {
    /// Requests a page of the members the requester does not see connected,
    /// neither themselves nor the banned; answer `offline_members`.
    FetchOfflineMembers {
        /// Nickname searched, by the rule of `search_members`; `null`:
        /// everyone. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        query: Option<MemberQuery>,
        /// Members after this place; `null`: the first ones. The field is
        /// required.
        #[serde(deserialize_with = "Option::deserialize")]
        after: Option<OfflineCursor>,
    },
    /// Requests a page of the active bans; answer `bans`.
    FetchBans {
        /// Nickname searched, or start of the key of an identity that never
        /// came; `null`: every ban. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        query: Option<MemberQuery>,
        /// Bans after this place; `null`: the first ones. The field is
        /// required.
        #[serde(deserialize_with = "Option::deserialize")]
        after: Option<BanCursor>,
    },
}

/// Message of the server of protocol 16, tagged by the `type` field; carried
/// by `ServerMessage::Members`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MemberEvent {
    /// Answer to `fetch_offline_members`, to the requester only.
    OfflineMembers {
        /// Answered request.
        request_id: RequestId,
        /// At most 50: the last one gone first, those without a date last.
        members: OfflineMembers,
        /// Results of the search on every page, or offline members without a
        /// search.
        total: MemberCount,
        /// Are there members left after this page?
        state: HistoryState,
    },
    /// Answer to `fetch_bans`, to the requester only.
    Bans {
        /// Answered request.
        request_id: RequestId,
        /// At most 50, the most recent first.
        bans: BanPage,
        /// Results of the search on every page, or active bans without a
        /// search.
        total: MemberCount,
        /// Are there bans left after this page?
        state: HistoryState,
    },
    /// The offline members or the bans may have changed, sent to the admins:
    /// someone left, a ban, its lifting or a role changed. It says nothing
    /// more: an invisible member would be told apart (F586).
    MembersChanged,
}
