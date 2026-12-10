//! Framing: how one message and its bytes travel over a pipe.
//!
//! ```text
//! u32 LE  length of everything after this field
//! u16 LE  protocol version
//! u32 LE  header length
//! header  one message, postcard-encoded
//! payload raw bytes (a file range, a tile's pixels), possibly empty
//! ```

use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;
use zeroize::Zeroize;

use crate::PROTOCOL_VERSION;

/// The largest frame either side sends or accepts: 64 MiB, room for a 4096 × 4096 RGBA tile.
/// [`read_frame`] rejects a longer length before allocating anything.
pub const MAX_FRAME: u32 = 64 * 1024 * 1024;

/// The bytes after the length prefix that every frame has: the version and the header length.
const FIXED: u32 = 2 + 4;

/// Why a frame couldn't be read or written.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ProtocolError {
    /// The pipe closed cleanly between frames: the other side exited or shut down.
    #[error("the pipe closed")]
    Closed,
    /// The pipe closed in the middle of a frame.
    #[error("the frame was cut short")]
    Truncated,
    /// The frame is longer than the limit.
    #[error("a frame of {len} bytes is over the {max}-byte limit")]
    TooLarge {
        /// The frame's declared (or, when writing, actual) length.
        len: u64,
        /// The limit.
        max: u32,
    },
    /// The frame came from another version of the protocol.
    #[error("protocol version {found}, expected {PROTOCOL_VERSION}")]
    Version {
        /// The version the frame carries.
        found: u16,
    },
    /// The frame's lengths don't add up.
    #[error("malformed frame: {0}")]
    Malformed(&'static str),
    /// The header isn't a message of the expected type.
    #[error("the message could not be decoded: {0}")]
    Decode(postcard::Error),
    /// The message could not be encoded.
    #[error("the message could not be encoded: {0}")]
    Encode(postcard::Error),
    /// The pipe failed.
    #[error("the pipe failed: {0}")]
    Io(#[from] io::Error),
}

/// Writes `msg` and `payload` as one frame to `w`, then flushes it.
///
/// # Errors
/// [`ProtocolError::TooLarge`] when the frame would pass [`MAX_FRAME`], `Encode` and `Io`.
pub fn write_frame<W: Write, M: Serialize>(w: &mut W, msg: &M, payload: &[u8]) -> Result<(), ProtocolError> {
    // The header may hold a password: wipe it however this function returns.
    let header = zeroize::Zeroizing::new(postcard::to_allocvec(msg).map_err(ProtocolError::Encode)?);
    let len = u64::from(FIXED) + header.len() as u64 + payload.len() as u64;
    let (Ok(len32), Ok(header_len)) = (u32::try_from(len), u32::try_from(header.len())) else {
        return Err(ProtocolError::TooLarge { len, max: MAX_FRAME });
    };
    if len32 > MAX_FRAME {
        return Err(ProtocolError::TooLarge { len, max: MAX_FRAME });
    }
    w.write_all(&len32.to_le_bytes())?;
    w.write_all(&PROTOCOL_VERSION.to_le_bytes())?;
    w.write_all(&header_len.to_le_bytes())?;
    w.write_all(&header)?;
    w.write_all(payload)?;
    w.flush()?;
    Ok(())
}

/// Reads one frame from `r`: its message and its payload. Frames longer than `max` (at most
/// [`MAX_FRAME`]) are rejected before anything is allocated.
///
/// # Errors
/// [`ProtocolError::Closed`] at a clean end of input, `Truncated` when it ends mid-frame,
/// `TooLarge`, `Version`, `Malformed`, `Decode` and `Io`.
pub fn read_frame<R: Read, M: DeserializeOwned>(r: &mut R, max: u32) -> Result<(M, Vec<u8>), ProtocolError> {
    let mut prefix = [0_u8; 4];
    match read_full(r, &mut prefix)? {
        0 => return Err(ProtocolError::Closed),
        4 => {}
        _ => return Err(ProtocolError::Truncated),
    }
    let len = u32::from_le_bytes(prefix);
    let max = max.min(MAX_FRAME);
    if len > max {
        return Err(ProtocolError::TooLarge {
            len: u64::from(len),
            max,
        });
    }
    if len < FIXED {
        return Err(ProtocolError::Malformed("shorter than its fixed fields"));
    }
    let mut fixed = [0_u8; 6];
    read_exact(r, &mut fixed)?;
    let [v0, v1, h0, h1, h2, h3] = fixed;
    let found = u16::from_le_bytes([v0, v1]);
    if found != PROTOCOL_VERSION {
        return Err(ProtocolError::Version { found });
    }
    let header_len = u32::from_le_bytes([h0, h1, h2, h3]);
    let rest = len - FIXED;
    if header_len > rest {
        return Err(ProtocolError::Malformed("the header is longer than the frame"));
    }
    let mut header = zeroize::Zeroizing::new(vec![0_u8; header_len as usize]);
    read_exact(r, &mut header)?;
    let mut payload = vec![0_u8; (rest - header_len) as usize];
    read_exact(r, &mut payload)?;
    let msg = postcard::from_bytes(&header).map_err(ProtocolError::Decode)?;
    header.zeroize();
    Ok((msg, payload))
}

/// Fills `buf` unless the input ends first; returns the bytes read.
fn read_full<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<usize, ProtocolError> {
    let mut filled = 0;
    while let Some(rest) = buf.get_mut(filled..).filter(|rest| !rest.is_empty()) {
        match r.read(rest) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(ProtocolError::Io(e)),
        }
    }
    Ok(filled)
}

/// Fills `buf`; an early end of input is [`ProtocolError::Truncated`].
fn read_exact<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<(), ProtocolError> {
    if read_full(r, buf)? == buf.len() {
        Ok(())
    } else {
        Err(ProtocolError::Truncated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Charsets, DocId, EditCall, EditReport, EditedPage, EngineLimits, FailureKind, FontFace, FromEngine,
        PageDimensions, Password, Priority, Query, ReqId, Reversal, SandboxLevel, TileFormat, TileRequest, ToEngine,
    };

    fn encode<M: Serialize>(msg: &M, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        assert!(write_frame(&mut out, msg, payload).is_ok());
        out
    }

    fn round_trip<M: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(msg: &M, payload: &[u8]) {
        let bytes = encode(msg, payload);
        let decoded: Result<(M, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), MAX_FRAME);
        match decoded {
            Ok((back, back_payload)) => {
                assert_eq!((&back, back_payload.as_slice()), (msg, payload));
            }
            Err(e) => panic!("{msg:?} did not round-trip: {e}"),
        }
    }

    /// The Organise mode's reads, and their answer.
    fn query_messages(req: ReqId, doc: DocId) -> (Vec<ToEngine>, FromEngine) {
        let log = r#"{"v":1,"ops":[{"op":"deletePages","args":{"pages":["p1.0"]}}]}"#.into();
        let queries = [
            Query::WouldViolate { log },
            Query::PageBoxes { index: 2 },
            Query::LabelRanges,
            Query::Outline,
            Query::NamedDestination { name: "intro".into() },
            Query::NamedDestinations,
            Query::InitialView,
            Query::Attachments,
            Query::XmpPacket,
            Query::PageText { index: 3 },
            Query::AttachmentLimit,
            Query::AttachmentChecksum { id: "a3".into() },
            Query::AddedObjects { index: 0 },
            Query::ContentObjects { index: 1 },
            Query::PathDetails {
                index: 1,
                object: r#"{"ordinal":4,"hash":"00000000000000ff"}"#.into(),
            },
            Query::TextRuns { index: 2 },
            Query::PlanEditText {
                op: r#"{"page":"p1.0","run":{"object":{"ordinal":2,"hash":"00000000000000ff"},"start":0,"end":3},"text":"Hi"}"#
                    .into(),
            },
            Query::PageMarks,
            Query::Reflow,
            Query::Metadata,
        ];
        let asked = queries
            .into_iter()
            .map(|query| ToEngine::Query {
                req,
                doc,
                query,
                urgent: false,
            })
            .collect();
        (
            asked,
            FromEngine::Answer {
                req,
                doc,
                json: "[]".into(),
            },
        )
    }

    /// A source of pages added to a document, and the answer.
    fn source_messages(req: ReqId, doc: DocId) -> (ToEngine, FromEngine) {
        (
            ToEngine::AddSource {
                req,
                doc,
                source: DocId(4),
                password: Some(Password::new("hunter2".into())),
            },
            FromEngine::SourceAdded {
                req,
                doc,
                source_id: "ab".repeat(32),
                pages: vec!["p1.0".into(), "p2.0".into()],
            },
        )
    }

    /// A merge into a new document.
    fn merge_message(req: ReqId, doc: DocId) -> ToEngine {
        ToEngine::Save {
            req,
            doc,
            call: crate::SaveCall::Merge(crate::MergeRequest {
                title: "open".into(),
                files: vec![crate::MergeFile {
                    source: DocId(5),
                    password: Some(Password::new("hunter2".into())),
                    title: "other".into(),
                }],
                outline: crate::MergeOutline::PerFile,
                fields: crate::MergeFields::Link,
            }),
        }
    }

    /// A copy with a change a signature refused.
    fn copy_with_message(req: ReqId, doc: DocId) -> ToEngine {
        ToEngine::Save {
            req,
            doc,
            call: crate::SaveCall::CopyWith {
                log: r#"{"v":1,"ops":[{"op":"rotatePage","args":{"page":"p1.0","rotate":90}}]}"#.into(),
                request: crate::SaveRequest {
                    rewrite: true,
                    invalidate_signatures: true,
                    ..crate::SaveRequest::default()
                },
            },
        }
    }

    /// An attached file saved out.
    fn attachment_message(req: ReqId, doc: DocId) -> ToEngine {
        ToEngine::Save {
            req,
            doc,
            call: crate::SaveCall::Attachment { id: "a3".into() },
        }
    }

    /// A part of Split document.
    fn part_message(req: ReqId, doc: DocId) -> ToEngine {
        ToEngine::Save {
            req,
            doc,
            call: crate::SaveCall::Part {
                pages: vec!["p1.0".into(), "p3.0".into()],
            },
        }
    }

    /// A move over twenty steps through the edit history.
    fn walk_message(req: ReqId, doc: DocId) -> ToEngine {
        ToEngine::Edit {
            req,
            doc,
            call: EditCall::Walk {
                way: crate::HistoryWay::Redo,
                steps: 20,
            },
        }
    }

    fn to_engine_messages() -> Vec<ToEngine> {
        let req = ReqId(7);
        let doc = DocId(3);
        vec![
            ToEngine::Hello {
                version: PROTOCOL_VERSION,
                limits: Box::new(EngineLimits {
                    max_render_side: Some(16_384),
                    ..EngineLimits::default()
                }),
            },
            ToEngine::OpenDocument { req, doc, len: 1 << 40 },
            ToEngine::UnlockDocument {
                req,
                doc,
                password: Password::new("hunter2".into()),
            },
            ToEngine::RangeData { req, offset: 99 },
            ToEngine::RangeFailed {
                req,
                kind: FailureKind::Io,
                message: "truncated".into(),
            },
            ToEngine::GetPageInfo { req, doc },
            ToEngine::GetProperties { req, doc },
            ToEngine::Edit {
                req,
                doc,
                call: EditCall::Apply {
                    log: r#"{"v":1,"ops":[{"op":"rotatePage","args":{"page":"p1.0","rotate":90}}]}"#.into(),
                },
            },
            ToEngine::Edit {
                req,
                doc,
                call: EditCall::Undo,
            },
            ToEngine::Save {
                req,
                doc,
                call: crate::SaveCall::Write(crate::SaveRequest {
                    rewrite: true,
                    invalidate_signatures: false,
                    metadata_date: Some("2026-11-15T10:00:00Z".into()),
                    instance_id: Some([7; 16]),
                }),
            },
            ToEngine::Save {
                req,
                doc,
                call: crate::SaveCall::Read {
                    offset: 1 << 33,
                    len: 1 << 20,
                },
            },
            ToEngine::Save {
                req,
                doc,
                call: crate::SaveCall::Adopt,
            },
            ToEngine::RenderTile(TileRequest {
                req,
                doc,
                page: 2,
                scale: 2.0,
                rotation: crate::ViewRotation::None,
                appearance: crate::TileAppearance::Original,
                x: 512,
                y: 0,
                w: 512,
                h: 256,
                format: TileFormat::Rgba8,
                priority: Priority::Visible,
            }),
            ToEngine::Cancel { req },
            ToEngine::CloseDocument { doc },
            ToEngine::Shutdown,
            ToEngine::Fonts {
                faces: vec![FontFace {
                    id: 3,
                    family: "Noto Sans CJK SC".into(),
                    style: "Bold".into(),
                    weight: 700,
                    italic: false,
                    charsets: Charsets::ANSI.with(Charsets::GB2312),
                }],
            },
            ToEngine::FontData { req },
            ToEngine::FontFailed {
                req,
                message: "too large".into(),
            },
            ToEngine::RenderPrintBand(crate::PrintBandRequest {
                req,
                doc,
                page: 4,
                dpi: 300,
                band: 2,
                format: TileFormat::Bgra8,
            }),
        ]
    }

    fn from_engine_messages() -> Vec<FromEngine> {
        let req = ReqId(9);
        let doc = DocId(1);
        vec![
            FromEngine::Ready {
                version: PROTOCOL_VERSION,
                pid: 4242,
                sandboxed: SandboxLevel {
                    layers: vec![crate::Layer::Seccomp, crate::Layer::Landlock { abi: 4, full: false }],
                },
            },
            FromEngine::ReadRange {
                req,
                doc,
                offset: 1 << 33,
                len: 262_144,
            },
            FromEngine::Opened {
                req,
                doc,
                page_count: 0,
                encrypted: true,
                needs_password: true,
                repaired: false,
            },
            FromEngine::NeedsPassword { req, doc },
            FromEngine::Unlocked {
                req,
                doc,
                page_count: 12,
                repaired: true,
            },
            FromEngine::PageInfo {
                req,
                doc,
                sizes: vec![PageDimensions {
                    width: 612.0,
                    height: 792.0,
                    rotate: 90,
                }],
                ids: vec!["p4.0".into()],
            },
            FromEngine::Properties {
                req,
                doc,
                json: r#"{"properties":{"pageCount":1}}"#.into(),
            },
            FromEngine::Edited {
                req,
                doc,
                report: Box::new(EditReport {
                    changed: true,
                    reversal: Some(Reversal::Partial),
                    touched: vec!["p4.0".into()],
                    page_order: Some(vec!["p4.0".into()]),
                    pages: vec![EditedPage {
                        id: "p4.0".into(),
                        size: PageDimensions {
                            width: 792.0,
                            height: 612.0,
                            rotate: 180,
                        },
                    }],
                    created_outline_items: vec!["o1".into()],
                    created_annotations: Vec::new(),
                    outline_repaired: false,
                    sanitised: Some(r#"{"schema":"laminapdf.sanitise/1"}"#.into()),
                    security: Some(r#"{"forbidden":[]}"#.into()),
                    walked: vec![Reversal::Applied, Reversal::Skipped],
                }),
            },
            FromEngine::Tile {
                req,
                w: 2,
                h: 1,
                format: TileFormat::Rgba8,
            },
            FromEngine::Error {
                req: Some(req),
                kind: FailureKind::WrongPassword,
                message: "wrong password".into(),
            },
            FromEngine::Error {
                req: None,
                kind: FailureKind::Protocol,
                message: "bad frame".into(),
            },
            FromEngine::Heartbeat,
            FromEngine::FontRequest { req, font: 3 },
            FromEngine::PrintBand {
                req,
                dpi: 300,
                width: 2480,
                height: 3508,
                y: 1690,
                rows: 1690,
                bands: 3,
                format: TileFormat::Bgra8,
            },
        ]
    }

    #[test]
    fn every_message_to_the_engine_should_round_trip() {
        for msg in to_engine_messages()
            .into_iter()
            .chain(query_messages(ReqId(7), DocId(3)).0)
            .chain([
                source_messages(ReqId(7), DocId(3)).0,
                merge_message(ReqId(7), DocId(3)),
                copy_with_message(ReqId(7), DocId(3)),
                part_message(ReqId(7), DocId(3)),
                walk_message(ReqId(7), DocId(3)),
                attachment_message(ReqId(7), DocId(3)),
            ])
        {
            round_trip(&msg, b"");
        }
    }

    #[test]
    fn a_file_to_attach_should_round_trip_beside_its_message() {
        round_trip(
            &ToEngine::AddBlob {
                req: ReqId(7),
                doc: DocId(3),
            },
            b"attached bytes",
        );
        round_trip(
            &FromEngine::BlobAdded {
                req: ReqId(7),
                doc: DocId(3),
                blob: "ab".repeat(32),
            },
            b"",
        );
    }

    /// The answers to a save, apart from the other messages to keep each list short.
    fn saved_messages() -> Vec<FromEngine> {
        let req = ReqId(9);
        let doc = DocId(1);
        vec![
            FromEngine::Saved {
                req,
                doc,
                answer: Box::new(crate::SaveAnswer::Planned(crate::PlanReport {
                    mode: None,
                    refusal: Some("would-invalidate-signatures".into()),
                    constraint: crate::PlanConstraint::AppendOnly,
                    signatures: vec![crate::PlanSignature {
                        kind: crate::SignatureRole::Approval,
                        field: Some("Signature1".into()),
                    }],
                    would_invalidate: Vec::new(),
                    conformance_warnings: vec![r#"{"code":"pdfa-one-author"}"#.into()],
                    unchanged: false,
                })),
            },
            FromEngine::Saved {
                req,
                doc,
                answer: Box::new(crate::SaveAnswer::Written(crate::SaveWritten {
                    mode: crate::SavedAs::Incremental,
                    len: 2048,
                    history_cleared: false,
                    metadata_not_updated: true,
                })),
            },
        ]
    }

    #[test]
    fn every_message_from_the_engine_should_round_trip() {
        let answer = query_messages(ReqId(9), DocId(1)).1;
        for msg in from_engine_messages()
            .into_iter()
            .chain(saved_messages())
            .chain([answer, source_messages(ReqId(9), DocId(1)).1])
        {
            round_trip(&msg, b"");
        }
    }

    #[test]
    fn a_payload_should_round_trip_beside_its_message() {
        round_trip(
            &FromEngine::Tile {
                req: ReqId(1),
                w: 2,
                h: 1,
                format: TileFormat::Rgba8,
            },
            &[1, 2, 3, 4, 5, 6, 7, 8],
        );
    }

    #[test]
    fn frames_should_read_back_to_back_from_one_stream() {
        let mut stream = encode(&ToEngine::Shutdown, b"");
        stream.extend(encode(&ToEngine::Cancel { req: ReqId(5) }, b"xy"));
        let mut r = stream.as_slice();
        let first: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut r, MAX_FRAME);
        let second: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut r, MAX_FRAME);
        let third: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut r, MAX_FRAME);
        assert!(matches!(
            (first, second, third),
            (
                Ok((ToEngine::Shutdown, _)),
                Ok((ToEngine::Cancel { req: ReqId(5) }, _)),
                Err(ProtocolError::Closed)
            )
        ));
    }

    #[test]
    fn an_oversized_length_should_be_rejected_before_reading_on() {
        // Only the prefix exists: a reader that allocated or read on would fail differently.
        let bytes = (MAX_FRAME + 1).to_le_bytes();
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), MAX_FRAME);
        assert!(matches!(result, Err(ProtocolError::TooLarge { .. })));
    }

    #[test]
    fn a_length_over_the_callers_limit_should_be_rejected() {
        let bytes = encode(&ToEngine::Shutdown, &[0; 64]);
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), 16);
        assert!(matches!(result, Err(ProtocolError::TooLarge { .. })));
    }

    #[test]
    fn writing_an_oversized_frame_should_fail() {
        let payload = vec![0_u8; MAX_FRAME as usize];
        let result = write_frame(&mut Vec::new(), &ToEngine::Shutdown, &payload);
        assert!(matches!(result, Err(ProtocolError::TooLarge { .. })));
    }

    #[test]
    fn another_protocol_version_should_be_rejected() {
        let mut bytes = encode(&ToEngine::Shutdown, b"");
        if let Some(version) = bytes.get_mut(4..6) {
            version.copy_from_slice(&(PROTOCOL_VERSION + 1).to_le_bytes());
        }
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), MAX_FRAME);
        assert!(matches!(result, Err(ProtocolError::Version { found }) if found == PROTOCOL_VERSION + 1));
    }

    #[test]
    fn a_truncated_payload_should_be_rejected() {
        let bytes = encode(
            &ToEngine::RangeData {
                req: ReqId(1),
                offset: 0,
            },
            &[7; 100],
        );
        let cut = bytes.get(..bytes.len() - 1).unwrap_or_default();
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut &cut[..], MAX_FRAME);
        assert!(matches!(result, Err(ProtocolError::Truncated)));
    }

    #[test]
    fn a_truncated_prefix_should_be_rejected() {
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut &[1_u8, 0][..], MAX_FRAME);
        assert!(matches!(result, Err(ProtocolError::Truncated)));
    }

    #[test]
    fn a_header_longer_than_its_frame_should_be_rejected() {
        let mut bytes = encode(&ToEngine::Shutdown, b"");
        if let Some(header_len) = bytes.get_mut(6..10) {
            header_len.copy_from_slice(&1000_u32.to_le_bytes());
        }
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), MAX_FRAME);
        assert!(matches!(result, Err(ProtocolError::Malformed(_))));
    }

    #[test]
    fn a_frame_shorter_than_its_fixed_fields_should_be_rejected() {
        let bytes = 3_u32.to_le_bytes();
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), MAX_FRAME);
        assert!(matches!(result, Err(ProtocolError::Malformed(_))));
    }

    #[test]
    fn a_header_of_the_other_direction_should_fail_to_decode() {
        let bytes = encode(&FromEngine::Heartbeat, b"");
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), MAX_FRAME);
        assert!(result.is_err());
    }

    #[test]
    fn debug_of_an_unlock_message_should_not_show_the_password() {
        let msg = ToEngine::UnlockDocument {
            req: ReqId(1),
            doc: DocId(1),
            password: Password::new("correct horse".into()),
        };
        assert!(!format!("{msg:?}").contains("correct horse"));
    }

    #[test]
    fn a_password_should_survive_the_frame() {
        let bytes = encode(
            &ToEngine::UnlockDocument {
                req: ReqId(1),
                doc: DocId(1),
                password: Password::new("pässwörd".into()),
            },
            b"",
        );
        let result: Result<(ToEngine, Vec<u8>), _> = read_frame(&mut bytes.as_slice(), MAX_FRAME);
        assert!(
            matches!(result, Ok((ToEngine::UnlockDocument { password, .. }, _)) if password.expose() == "pässwörd")
        );
    }

    /// A secret made at run time, so no password is written in the source.
    fn made_up() -> String {
        use std::hash::BuildHasher;
        format!("{:016x}", std::collections::hash_map::RandomState::new().hash_one(0_u8))
    }

    #[test]
    fn debug_of_an_op_log_should_not_show_a_protect_s_passwords() {
        let (user, owner) = (made_up(), made_up());
        let log = format!(r#"{{"v":1,"ops":[{{"op":"setEncryption","args":{{"user":"{user}","owner":"{owner}"}}}}]}}"#);
        let edit = ToEngine::Edit {
            req: ReqId(1),
            doc: DocId(1),
            call: EditCall::Apply { log: log.clone() },
        };
        let copy = crate::SaveCall::CopyWith {
            log,
            request: crate::SaveRequest::default(),
        };
        let given = EditCall::AuthenticateOwner {
            password: Password::new(owner.clone()),
        };
        for shown in [format!("{edit:?}"), format!("{copy:?}"), format!("{given:?}")] {
            assert!(!shown.contains(&user) && !shown.contains(&owner), "{shown}");
        }
    }
}
