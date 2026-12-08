//! Identité et jeton admin, en anglais.

use crate::i18n::identity::{IdentityLabel, IdentityText};

pub(crate) fn label(label: IdentityLabel) -> &'static str {
    match label {
        IdentityLabel::PurposeTitle => "What this file is for",
        IdentityLabel::Purpose => {
            "Your identity is a key kept on this computer. It is what each server recognizes \
             you by: your nickname and your roles, admin included, are tied to it. The exported \
             file lets you get it back on another computer or after reinstalling."
        }
        IdentityLabel::LossTitle => "What you lose without it",
        IdentityLabel::Loss => {
            "If this computer is lost or the app is reinstalled without an export, the identity \
             is lost: you come back as a stranger, your nicknames stay reserved for the old \
             identity and your admin rights are gone."
        }
        IdentityLabel::KeepTitle => "Where to keep it",
        IdentityLabel::Keep => {
            "Somewhere safe and private: a USB drive stored securely, a password manager, a backed-up \
             personal folder. Do not share it: it holds your secret key, and anyone who has it \
             can pass themselves off as you."
        }
        IdentityLabel::Path => "File (full path)",
        IdentityLabel::PickExport => "Choose where to export…",
        IdentityLabel::PickImport => "Choose a file…",
        IdentityLabel::Export => "Export",
        IdentityLabel::Import => "Import",
        IdentityLabel::Replace => "Replace my identity",
        IdentityLabel::BecomeAdmin => "Become admin",
        IdentityLabel::TokenHelp => {
            "On first start, the server shows a single-use token in its logs. The first person \
             to enter it becomes admin."
        }
        IdentityLabel::TokenField => "Token",
    }
}

pub(crate) fn text(text: &IdentityText) -> String {
    match text {
        IdentityText::PublicKey(key) => format!("PUBLIC KEY: {key}"),
    }
}
