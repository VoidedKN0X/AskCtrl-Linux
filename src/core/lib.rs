// SPDX-License-Identifier: GPL-3.0-only
//! AskCtrl's core without the GTK app around it: the providers' APIs and stream parsers, the
//! conversation tree, model prices, and the Markdown, TeX and code renderers' parsing parts.

pub mod api;
pub mod chat;
pub mod highlight;
pub mod latex;
pub mod md;
pub mod models;
pub mod sse;
