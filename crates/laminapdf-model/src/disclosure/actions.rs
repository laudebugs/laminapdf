//! Actions and scripts (§12.6): what each trigger fires, followed through `/Next`, once each.

use laminapdf_cos::{Dict, Object, Result, tolerant};

use super::{Action, Owner, Scan, Trigger, len, name_of};
use crate::document::Document;
use crate::outline::ActionKind;

/// Actions listed at most, so a file with a huge `/Next` graph stays bounded.
const MAX_ACTIONS: usize = 10_000;

/// Bookmarks read at most, so a hostile outline stays bounded.
const MAX_OUTLINE_ITEMS: usize = 100_000;

impl Scan<'_> {
    /// Each bookmark's `/A` (§12.3.3), the tree walked through `/First` and `/Next`, each item
    /// once, within [`MAX_OUTLINE_ITEMS`]; past it, the walk counts as cut short.
    pub(super) fn outlines(&mut self, catalog: &Dict) -> Result<()> {
        let Some(root) = catalog.get("Outlines") else {
            return Ok(());
        };
        let Some(root) = self.read(root)? else {
            return Ok(());
        };
        let mut stack: Vec<Object> = root
            .as_dict()
            .and_then(|d| d.get("First").cloned())
            .into_iter()
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut steps = 0_usize;
        while let Some(item) = stack.pop() {
            steps += 1;
            if steps > MAX_OUTLINE_ITEMS {
                self.out.actions_truncated = true;
                return Ok(());
            }
            let object = item.as_ref().map(|r| r.num);
            if object.is_some_and(|n| !seen.insert(n)) {
                continue;
            }
            let Some(value) = self.read(&item)? else { continue };
            let Some(dict) = value.as_dict() else { continue };
            if let Some(a) = dict.get("A") {
                self.actions(a, &Trigger::Activate, &Owner::Outline(object))?;
            }
            stack.extend(dict.get("Next").cloned());
            stack.extend(dict.get("First").cloned());
        }
        Ok(())
    }

    /// The catalog's `/OpenAction` and `/AA`, and the `/JavaScript` name tree.
    pub(super) fn document_actions(&mut self, catalog: &Dict) -> Result<()> {
        if let Some(open) = catalog.get("OpenAction") {
            // An array is a destination, not an action (§12.3.2).
            if self.read(open)?.is_some_and(|o| o.as_dict().is_some()) {
                self.actions(open, &Trigger::OpenAction, &Owner::Document)?;
            }
        }
        self.additional(catalog, &Owner::Document)?;
        if let Some(tree) = self.doc.name_tree("JavaScript")? {
            for (name, action) in tree.entries()? {
                let trigger = Trigger::NamedScript(String::from_utf8_lossy(&name).into_owned());
                self.actions(&action, &trigger, &Owner::Document)?;
            }
        }
        Ok(())
    }

    /// The actions of `dict`'s `/AA` dictionary, each under its key.
    pub(super) fn additional(&mut self, dict: &Dict, owner: &Owner) -> Result<()> {
        let Some(aa) = dict.get("AA") else {
            return Ok(());
        };
        let Some(aa) = self.read(aa)? else {
            return Ok(());
        };
        let Some(aa) = aa.as_dict() else {
            return Ok(());
        };
        for (key, action) in aa.iter() {
            let trigger = Trigger::Additional(String::from_utf8_lossy(key.as_bytes()).into_owned());
            self.actions(action, &trigger, owner)?;
        }
        Ok(())
    }

    /// The action at `start` and those its `/Next` reaches (a dictionary or an array of
    /// them), each listed once.
    pub(super) fn actions(&mut self, start: &Object, trigger: &Trigger, owner: &Owner) -> Result<()> {
        let mut stack = vec![start.clone()];
        while let Some(obj) = stack.pop() {
            if self.out.actions.len() >= MAX_ACTIONS {
                self.out.actions_truncated = true;
                return Ok(());
            }
            let object = obj.as_ref().map(|r| r.num);
            if let Some(num) = object
                && !self.seen_actions.insert(num)
            {
                continue;
            }
            let Some(action) = self.read(&obj)? else { continue };
            if let Some(items) = action.as_array() {
                stack.extend(items.iter().rev().cloned());
                continue;
            }
            let Some(dict) = action.as_dict() else { continue };
            // `/S` may be a reference to the name (pdf.js follows it); one that can't be read as a
            // name is still an action, of a type no one knows.
            let Some(s) = dict.get("S") else { continue };
            let kind = self
                .read(s)?
                .as_deref()
                .and_then(name_of)
                .unwrap_or_else(|| "?".to_owned());
            let kind = ActionKind::from_name(kind.as_bytes());
            let script_bytes = match kind {
                ActionKind::JavaScript => self.script_bytes(dict)?,
                _ => None,
            };
            let reaches_outside = self.doc.action_reaches_outside(dict)?;
            self.out.actions.push(Action {
                kind,
                trigger: trigger.clone(),
                owner: owner.clone(),
                object,
                script_bytes,
                reaches_outside,
            });
            if let Some(next) = dict.get("Next") {
                stack.push(next.clone());
            }
        }
        Ok(())
    }

    /// The length of a JavaScript action's `/JS`: a string's bytes, or a stream decoded (its
    /// stored length when decoding fails or passes `max_stream_decoded`).
    fn script_bytes(&self, action: &Dict) -> Result<Option<u64>> {
        let Some(js) = action.get("JS") else {
            return Ok(None);
        };
        let Some(js) = self.read(js)? else {
            return Ok(None);
        };
        Ok(match &*js {
            Object::String(s) => Some(len(s.bytes.len())),
            Object::Stream(s) => Some(len(
                tolerant(self.doc.decode_stream(s))?.map_or(s.data.len(), |d| d.len())
            )),
            _ => None,
        })
    }
}

/// The standard named actions (ISO 32000-2 Table 203): page moves. Any other name is a viewer's
/// own command (`/Print`, `/SaveAs`), which acts outside the page.
const STANDARD_NAMES: [&[u8]; 4] = [b"NextPage", b"PrevPage", b"FirstPage", b"LastPage"];

/// The action types whose target can be another file or the web while the type itself only moves
/// within the document or shows media (§12.6.4).
const MAY_LEAVE: [&[u8]; 7] = [
    b"GoTo",
    b"GoToE",
    b"Thread",
    b"Rendition",
    b"Movie",
    b"Sound",
    b"GoToDp",
];

/// The keys an action's target is reached through: renditions and media clips (`/R`, `/C`,
/// `/D` as a dictionary), file specifications (`/F`, `/UF`, `/FS`), sounds, movies, a `GoToE`
/// target (`/T`) and media criteria. A destination array, a page, `/Next` and `/P` are not
/// followed.
const TARGET_KEYS: [&str; 13] = [
    "R",
    "C",
    "D",
    "F",
    "UF",
    "FS",
    "Sound",
    "Movie",
    "Annotation",
    "MH",
    "BE",
    "SP",
    "T",
];

/// Objects read at most to decide one action's target.
const MAX_TARGET_OBJECTS: usize = 64;

impl Document {
    /// Whether `action`, an action dictionary whose type stays in the document (`GoTo`,
    /// `GoToE`, `Thread`, `Rendition`, `Movie`, `Sound`, `GoToDp`, `Named`), still reaches
    /// outside it: a target file (`/F`), a URL file specification (`/FS /URL`), a media clip
    /// or sound read from another file or the web, a rendition carrying a script (`/JS`), or a
    /// named action no standard defines (`/Print`). Other types answer false: whether they act
    /// outside the page is their type's to say. The target is read within a bound of objects;
    /// past it, the answer is yes.
    ///
    /// # Errors
    /// The reading errors that must propagate.
    ///
    /// Added in 0.7.0.
    pub fn action_reaches_outside(&self, action: &Dict) -> Result<bool> {
        let Some(s) = action.get("S") else {
            return Ok(false);
        };
        let kind = self.read(s)?;
        let Some(kind) = kind.as_deref().and_then(|k| match k {
            Object::Name(n) => Some(n.as_bytes().to_vec()),
            _ => None,
        }) else {
            return Ok(false);
        };
        if kind == b"Named" {
            let named = action.get("N").map(|n| self.read(n)).transpose()?.flatten();
            return Ok(!named
                .as_deref()
                .is_some_and(|n| matches!(n, Object::Name(n) if STANDARD_NAMES.contains(&n.as_bytes()))));
        }
        if !MAY_LEAVE.contains(&kind.as_slice()) {
            return Ok(false);
        }
        if kind == b"Rendition" && action.contains_key("JS") {
            return Ok(true);
        }
        let mut stack: Vec<Dict> = vec![action.clone()];
        let mut seen = std::collections::BTreeSet::new();
        let mut read = 0_usize;
        while let Some(dict) = stack.pop() {
            // A file specification read from another file: a URL one, or one whose name has no
            // embedded copy beside it.
            if dict.get_name("FS") == Some(b"URL") {
                return Ok(true);
            }
            let embedded = dict.contains_key("EF");
            for key in TARGET_KEYS {
                let Some(value) = dict.get(key) else { continue };
                if matches!(value, Object::Array(_)) || value.as_ref().is_some_and(|r| !seen.insert(r.num)) {
                    continue;
                }
                read += 1;
                if read > MAX_TARGET_OBJECTS {
                    return Ok(true);
                }
                let Some(value) = self.read(value)? else { continue };
                match &*value {
                    Object::String(_) if matches!(key, "F" | "UF") && !embedded => return Ok(true),
                    Object::Dict(d) => stack.push(d.clone()),
                    Object::Stream(st) => stack.push(st.dict.clone()),
                    _ => {}
                }
            }
        }
        Ok(false)
    }
}
