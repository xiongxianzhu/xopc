//! Locate the owned entry and splice only its source range. Do not round-trip
//! the user's other settings through a value model (especially JSON numbers).
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{Value, json};
use std::{collections::HashSet, ops::Range};
use toml_edit::{Document, Item};

const INVALID: &str = "客户端配置格式无效或存在重复键，请先检查配置。";
const UNSUPPORTED: &str = "无法无损编辑此配置，请检查服务器表、注释和 xopc 字段类型。";
type Checked<T> = Result<T, &'static str>;

type Keys = &'static [&'static str];
const STANDARD: Keys = &["mcpServers", "xopc"];
const ZCODE: Keys = &["mcp", "servers", "xopc"];

pub(super) fn zget(text: &str) -> Result<Option<Value>, String> {
    Ok(Json::inspect(text, ZCODE)?.entry.map(|entry| entry.value))
}

pub(super) fn zedit(text: &str, value: Option<&Value>) -> Result<String, String> {
    Ok(edit_json(text, value, ZCODE)?)
}

pub(super) fn get(text: &str, toml: bool) -> Result<Option<Value>, String> {
    if toml {
        Ok(toml_entry(text)?.map(|(value, _)| value))
    } else {
        Ok(Json::inspect(text, STANDARD)?
            .entry
            .map(|entry| entry.value))
    }
}

pub(super) fn edit(text: &str, toml: bool, value: Option<&Value>) -> Result<String, String> {
    if !toml {
        return Ok(edit_json(text, value, STANDARD)?);
    }
    if value.is_some_and(|v| !v.is_object()) {
        return Err(UNSUPPORTED.into());
    }
    let output = edit_toml(text, value)?;
    if get(&output, toml)?.as_ref() != value {
        return Err(UNSUPPORTED.into());
    }
    Ok(output)
}

fn toml_entry(text: &str) -> Checked<Option<(Value, Range<usize>)>> {
    let doc = Document::parse(text).map_err(|_| INVALID)?;
    let Some(parent) = doc.as_table().get("mcp_servers") else {
        return Ok(None);
    };
    let servers = parent
        .as_table()
        .filter(|t| !t.is_dotted())
        .ok_or(UNSUPPORTED)?;
    let Some(entry) = servers.get("xopc") else {
        return Ok(None);
    };
    let table = entry
        .as_table()
        .filter(|t| !t.is_dotted() && !t.is_implicit())
        .ok_or(UNSUPPORTED)?;
    let mut span = entry.span().ok_or(UNSUPPORTED)?;
    let mut literal_spans = Vec::new();
    let mut result = json!({});
    for (key, item) in table.iter() {
        let end = item.span().ok_or(UNSUPPORTED)?.end;
        span.end = span.end.max(end);
        result[key] = match item {
            Item::Value(v) if v.is_str() => {
                literal_spans.push(v.span().ok_or(UNSUPPORTED)?);
                json!(v.as_str())
            }
            Item::Value(v) if v.is_array() => {
                let mut strings = vec![];
                for s in v.as_array().ok_or(UNSUPPORTED)? {
                    literal_spans.push(s.span().ok_or(UNSUPPORTED)?);
                    strings.push(s.as_str().ok_or(UNSUPPORTED)?);
                }
                json!(strings)
            }
            Item::Value(v) if v.is_bool() => json!(v.as_bool()),
            Item::Value(v) if v.is_integer() => json!(v.as_integer()),
            _ => return Err(UNSUPPORTED),
        }
    }
    // Preserve indentation, preceding comments and the following newline.
    // Refuse comments that would be removed or attached to a different key.
    let end = text[span.end..]
        .find('\n')
        .map_or(text.len(), |n| span.end + n);
    literal_spans.sort_by_key(|s| s.start);
    let mut pos = span.start;
    for literal in literal_spans {
        if literal.start < pos || text[pos..literal.start].contains('#') {
            return Err(UNSUPPORTED);
        }
        pos = literal.end;
    }
    if text[pos..end].contains('#') {
        return Err(UNSUPPORTED);
    }
    Ok(Some((result, span)))
}

fn edit_toml(text: &str, value: Option<&Value>) -> Checked<String> {
    let existing = toml_entry(text)?;
    if existing.as_ref().map(|(v, _)| v) == value {
        return Ok(text.into());
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut replacement = String::new();
    if let Some(value) = value {
        let mut table = toml_edit::Table::new();
        for (key, v) in value.as_object().ok_or(UNSUPPORTED)? {
            let item = match v {
                Value::String(s) => toml_edit::value(s.as_str()),
                Value::Array(items) => {
                    let mut arr = toml_edit::Array::new();
                    for s in items {
                        arr.push(s.as_str().ok_or(UNSUPPORTED)?);
                    }
                    toml_edit::value(arr)
                }
                Value::Bool(b) => toml_edit::value(*b),
                Value::Number(n) => toml_edit::value(n.as_i64().ok_or(UNSUPPORTED)?),
                _ => return Err(UNSUPPORTED),
            };
            table.insert(key, item);
        }
        let mut doc = toml_edit::DocumentMut::new();
        let mut parent = toml_edit::Table::new();
        parent.set_implicit(true);
        parent.insert("xopc", Item::Table(table));
        doc.insert("mcp_servers", Item::Table(parent));
        replacement = doc
            .to_string()
            .trim_end_matches('\n')
            .replace('\n', newline);
    }
    let mut out = text.to_owned();
    if let Some((_, span)) = existing {
        out.replace_range(span, &replacement);
    } else {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(newline)
        }
        out.push_str(&replacement);
        out.push_str(newline);
    }
    Ok(out)
}

struct Entry {
    value: Value,
    body: Range<usize>,
    removal: Range<usize>,
}
#[derive(Default)]
struct Location {
    entry: Option<Entry>,
    // Insertion point immediately after the final member's value, or after '{'.
    insert: usize,
    comma: bool,
    remaining: Keys,
}
struct Json<'a> {
    text: &'a str,
    offset: usize,
    location: Location,
}
#[derive(PartialEq, Eq, Copy, Clone)]
enum Scope {
    Parent(Keys),
    Entry,
    Other,
}
impl Json<'_> {
    fn inspect(text: &str, path: Keys) -> Checked<Location> {
        let mut parser = Json {
            text,
            offset: 0,
            location: Location {
                remaining: path,
                ..Location::default()
            },
        };
        parser.space();
        if parser.peek().is_none() {
            return Ok(parser.location);
        }
        parser.value(0, Scope::Parent(path))?;
        parser.space();
        if parser.peek().is_some() {
            return Err(INVALID);
        }
        Ok(parser.location)
    }
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.offset).copied()
    }
    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.offset += 1
        }
    }
    fn eat(&mut self, b: u8) -> bool {
        if self.peek() != Some(b) {
            return false;
        }
        self.offset += 1;
        true
    }
    fn atom<T: DeserializeOwned>(&mut self) -> Checked<T> {
        let mut stream =
            serde_json::Deserializer::from_str(&self.text[self.offset..]).into_iter::<T>();
        let v = stream.next().ok_or(INVALID)?.map_err(|_| INVALID)?;
        self.offset += stream.byte_offset();
        Ok(v)
    }
    fn value(&mut self, depth: usize, scope: Scope) -> Checked<()> {
        if depth > 96 {
            return Err(INVALID);
        }
        if self.eat(b'{') {
            return self.object(depth, scope);
        }
        if scope != Scope::Other {
            return Err(UNSUPPORTED);
        }
        if self.eat(b'[') {
            self.space();
            if self.eat(b']') {
                return Ok(());
            }
            loop {
                self.space();
                self.value(depth + 1, Scope::Other)?;
                self.space();
                if self.eat(b']') {
                    return Ok(());
                }
                if !self.eat(b',') {
                    return Err(INVALID);
                }
            }
        }
        if self.peek() == Some(b'"') {
            self.atom::<String>()?;
        } else if matches!(self.peek(), Some(b't' | b'f' | b'n' | b'-' | b'0'..=b'9')) {
            // Validate syntax without converting an unrelated number to f64.
            self.atom::<IgnoredAny>()?;
        } else {
            return Err(INVALID);
        }
        Ok(())
    }
    fn object(&mut self, depth: usize, scope: Scope) -> Checked<()> {
        let mut keys = HashSet::new();
        let mut insert = self.offset;
        self.space();
        if self.peek() != Some(b'}') {
            loop {
                let key_start = self.offset;
                let key = self.atom::<String>()?;
                let child = match scope {
                    Scope::Parent([next, tail @ ..]) if key == *next => {
                        if tail.is_empty() {
                            Scope::Entry
                        } else {
                            Scope::Parent(tail)
                        }
                    }
                    _ => Scope::Other,
                };
                if !keys.insert(key) {
                    return Err(INVALID);
                }
                self.space();
                if !self.eat(b':') {
                    return Err(INVALID);
                }
                self.space();
                let start = self.offset;
                self.value(depth + 1, child)?;
                let end = self.offset;
                self.space();
                let comma = self.eat(b',');
                if child == Scope::Entry {
                    let value: Value =
                        serde_json::from_str(&self.text[start..end]).map_err(|_| UNSUPPORTED)?;
                    let removal = if comma {
                        key_start..self.offset
                    } else {
                        insert..end
                    };
                    self.location.entry = Some(Entry {
                        value,
                        body: start..end,
                        removal,
                    });
                }
                insert = end;
                if !comma {
                    break;
                }
                self.space();
            }
        }
        if !self.eat(b'}') {
            return Err(INVALID);
        }
        // Keep the deepest existing parent so missing layers can be inserted
        // without serializing sibling settings.
        if let Scope::Parent(remaining) = scope
            && remaining.len() <= self.location.remaining.len()
        {
            self.location.remaining = remaining;
            self.location.insert = insert;
            self.location.comma = !keys.is_empty();
        }
        Ok(())
    }
}

fn edit_json(text: &str, value: Option<&Value>, path: Keys) -> Checked<String> {
    if value.is_some_and(|v| !v.is_object()) {
        return Err(UNSUPPORTED);
    }
    let location = Json::inspect(text, path)?;
    let mut out = text.to_string();
    if let Some(entry) = location.entry {
        match value {
            None => out.replace_range(entry.removal, ""),
            Some(v) if *v != entry.value => out.replace_range(entry.body, &v.to_string()),
            _ => (),
        }
    } else if let Some(v) = value {
        let mut object = v.clone();
        for &key in location.remaining.iter().rev() {
            object = json!({(key):object});
        }
        let encoded = object.to_string();
        if location.insert == 0 {
            out.push_str(&encoded);
        } else {
            let field = &encoded[1..encoded.len() - 1];
            out.insert_str(
                location.insert,
                &format!("{}{field}", if location.comma { "," } else { "" }),
            );
        }
    }
    if Json::inspect(&out, path)?.entry.as_ref().map(|e| &e.value) != value {
        return Err(UNSUPPORTED);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn server() -> Value {
        json!({"command":r#"C:\测试\xopc #工具.exe"#,"args":["--workspace","/abc","--allow-write"]})
    }
    #[test]
    fn create_replace_remove() {
        for toml in [false, true] {
            for before in ["", " \r\n", "\n"] {
                assert_eq!(get(before, toml).unwrap(), None);
                assert_eq!(edit(before, toml, None).unwrap(), before);
                let text = edit(before, toml, Some(&server())).unwrap();
                assert_eq!(get(&text, toml).unwrap(), Some(server()));
                let change = json!({"command":"x","args":[]});
                let updated = edit(&text, toml, Some(&change)).unwrap();
                assert_eq!(get(&updated, toml).unwrap(), Some(change));
                assert_eq!(
                    get(&edit(&updated, toml, None).unwrap(), toml).unwrap(),
                    None
                );
            }
        }
    }
    #[test]
    fn json_preserves_lexemes_and_detects_duplicate_keys() {
        let before = r#"{"large":123456789123456789123456789,"list":[1.0000,-0,1e400,{"escape":"\u0041"}],"mcpServers":{ "other" :true }}"#;
        let text = edit(before, false, Some(&server())).unwrap();
        assert_eq!(edit(&text, false, None).unwrap(), before);
        for invalid in [
            r#"{"outer":[{"a":1,"\u0061":2}]}"#,
            r#"{"mcpServers":{"xopc":{},"x\u006fpc":{}}}"#,
            r#"{"a":1,"a":2}"#,
            r#"{"a":01}"#,
            r#"{"a":1,}"#,
            r#"{"a":1.}"#,
            r#"{"a":3e}"#,
            r#"{"a":false} trailing"#,
            r#"{"a":/*secret*/42}"#,
            r#"{"mcpServers":[]}"#,
            r#"{"mcpServers":{"xopc":true}}"#,
        ] {
            assert!(get(invalid, false).is_err(), "{invalid}");
            assert!(
                !edit(invalid, false, Some(&server()))
                    .unwrap_err()
                    .contains("secret")
            );
        }
    }
    #[test]
    fn json_removal_positions() {
        for inner in [
            r#""xopc":{},"a":{}"#,
            r#""a":{},"xopc":{}"#,
            r#""a":{}, "xopc":{}, "b":{}"#,
            r#""xopc":{}"#,
        ] {
            let input = format!("{{\"mcpServers\":{{ {inner} }} }}");
            let mut expected: Value = serde_json::from_str(&input).unwrap();
            expected["mcpServers"]
                .as_object_mut()
                .unwrap()
                .remove("xopc");
            let after = edit(&input, false, None).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&after).unwrap(), expected);
        }
    }
    #[test]
    fn toml_only_changes_target_table() {
        let head = "# 保留\r\n[mcp_servers.other]\r\nvalue = 1_000 # 注释\r\n";
        let tail = "\r\n# 保留\r\n[other]\r\na = 12.00\r\n";
        let text =
            format!("{head}[mcp_servers.xopc]\r\nargs=[\r\n 'abc',\r\n]\r\ncommand='x'{tail}");
        let updated = edit(&text, true, Some(&server())).unwrap();
        assert!(updated.starts_with(head) && updated.ends_with(tail));
        assert_eq!(edit(&updated, true, None).unwrap(), format!("{head}{tail}"));
        for bad in [
            "[mcp_servers.xopc]\ncommand='secret' # private",
            "[mcp_servers.xopc]\ncommand='x'\ncommand='y'",
            "mcp_servers = {}",
            "mcp_servers.xopc.command='abc'",
            "[mcp_servers.xopc]\nargs=[# lost\n'a']",
            "[mcp_servers.xopc.env]\nname='secret'",
            "[broken",
        ] {
            assert!(
                !edit(bad, true, Some(&server()))
                    .unwrap_err()
                    .contains("secret"),
                "{bad}"
            );
        }
    }

    #[test]
    fn zcode_creates_missing_layers_without_touching_legacy_or_other_values() {
        for text in [
            "",
            "{}",
            r#"{"mcpServers":{"xopc":{"command":"legacy"}}}"#,
            r#"{"mcp":{"tools":true}}"#,
            r#"{"mcp":{"servers":{ "other":1e300 }}}"#,
        ] {
            assert_eq!(zget(text).unwrap(), None);
            let added = zedit(text, Some(&server())).unwrap();
            let decoded: Value = serde_json::from_str(&added).unwrap();
            assert_eq!(decoded["mcp"]["servers"]["xopc"], server());
            let changed = json!({"command":"x","args":["a"]});
            let updated = zedit(&added, Some(&changed)).unwrap();
            assert_eq!(zget(&updated).unwrap(), Some(changed));
            assert_eq!(get(&updated, false).unwrap(), get(text, false).unwrap());
            assert_eq!(zget(&zedit(&updated, None).unwrap()).unwrap(), None);
        }
        let before = r#"{"mcp":{"value":-0,"servers":{ "other":123456789123456789123456789 }},"tail":"\u0041"}"#;
        let added = zedit(before, Some(&server())).unwrap();
        assert_eq!(zedit(&added, None).unwrap(), before);
    }

    #[test]
    fn zcode_refuses_ambiguous_or_damaged_json() {
        for input in [
            r#"{"mcp":null}"#,
            r#"{"mcp":{"servers":[]}}"#,
            r#"{"mcp":{"servers":{"xopc":1}}}"#,
            r#"{"mcp":{"servers":{},"\u0073ervers":{}}}"#,
            r#"{"mcp":{"servers":{"xopc":{},"xopc":{}}}}"#,
            r#"{"mcp":{/* secret */}}"#,
        ] {
            assert!(zget(input).is_err());
            assert!(
                !zedit(input, Some(&server()))
                    .unwrap_err()
                    .contains("secret")
            );
        }
    }
}
