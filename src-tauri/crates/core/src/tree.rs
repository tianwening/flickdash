use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_NODES: usize = 2000;
pub const MAX_DEPTH: usize = 32;
pub const MAX_STRING: usize = 20_000;
pub const MAX_ARRAY: usize = 500;
pub const MAX_TREE_BYTES: usize = 1_000_000;

pub const ALLOWED_TYPES: &[&str] = &[
    "__screen",
    "#text",
    "List",
    "List.Item",
    "List.Section",
    "List.EmptyView",
    "List.Item.Detail",
    "List.Dropdown",
    "List.Dropdown.Item",
    "List.Dropdown.Section",
    "Detail",
    "Detail.Metadata",
    "Detail.Metadata.Label",
    "Detail.Metadata.Link",
    "Detail.Metadata.Separator",
    "Detail.Metadata.TagList",
    "Detail.Metadata.TagList.Item",
    "Grid",
    "Grid.Item",
    "Grid.Section",
    "Grid.EmptyView",
    "Grid.Dropdown",
    "Grid.Dropdown.Item",
    "Grid.Dropdown.Section",
    "ActionPanel",
    "ActionPanel.Section",
    "ActionPanel.Submenu",
    "Action",
    "Form",
    "Form.TextField",
    "Form.PasswordField",
    "Form.TextArea",
    "Form.Checkbox",
    "Form.Dropdown",
    "Form.Dropdown.Item",
    "Form.Dropdown.Section",
    "Form.TagPicker",
    "Form.TagPicker.Item",
    "Form.DatePicker",
    "Form.FilePicker",
    "Form.Separator",
    "Form.Description",
    "Form.LinkAccessory",
    "MenuBarExtra",
    "MenuBarExtra.Item",
    "MenuBarExtra.Submenu",
    "MenuBarExtra.Section",
    "MenuBarExtra.Separator",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderNode {
    #[serde(default)]
    pub id: u64,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub props: serde_json::Map<String, Value>,
    #[serde(default)]
    pub children: Vec<RenderNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderTree {
    pub children: Vec<RenderNode>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TreeError {
    #[error("unknown node type: {0}")]
    UnknownType(String),
    #[error("tree has too many nodes")]
    TooManyNodes,
    #[error("tree is too deep")]
    TooDeep,
    #[error("tree payload is too large")]
    TooLarge,
    #[error("value too large at {0}")]
    ValueTooLarge(String),
    #[error("invalid handler handle: {0}")]
    InvalidHandle(String),
    #[error("unsupported encoded value: {0}")]
    UnsupportedValue(String),
}

pub fn is_valid_handler_id(value: &str) -> bool {
    let Some((node, prop)) = value.split_once(':') else {
        return false;
    };
    !node.is_empty()
        && node.chars().all(|item| item.is_ascii_digit())
        && !prop.is_empty()
        && prop.len() <= 128
        && prop
            .chars()
            .all(|item| item.is_ascii_alphanumeric() || item == '_' || item == '.')
}

fn validate_value(value: &Value, path: &str) -> Result<(), TreeError> {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
        Value::String(text) => {
            if text.len() > MAX_STRING {
                Err(TreeError::ValueTooLarge(path.to_string()))
            } else {
                Ok(())
            }
        }
        Value::Array(items) => {
            if items.len() > MAX_ARRAY {
                return Err(TreeError::ValueTooLarge(path.to_string()));
            }
            for (index, item) in items.iter().enumerate() {
                validate_value(item, &format!("{path}.{index}"))?;
            }
            Ok(())
        }
        Value::Object(map) => {
            if map.len() > MAX_ARRAY {
                return Err(TreeError::ValueTooLarge(path.to_string()));
            }
            for (key, item) in map {
                let next = format!("{path}.{key}");
                match key.as_str() {
                    "$fn" => {
                        let handle = item.as_str().unwrap_or_default();
                        if !is_valid_handler_id(handle) {
                            return Err(TreeError::InvalidHandle(handle.to_string()));
                        }
                    }
                    "$date" => {
                        if !item.is_string() {
                            return Err(TreeError::UnsupportedValue(next));
                        }
                    }
                    other if other.starts_with('$') => {
                        return Err(TreeError::UnsupportedValue(next));
                    }
                    _ => validate_value(item, &next)?,
                }
            }
            Ok(())
        }
    }
}

fn validate_node(node: &RenderNode, depth: usize, count: &mut usize) -> Result<(), TreeError> {
    if depth > MAX_DEPTH {
        return Err(TreeError::TooDeep);
    }
    *count += 1;
    if *count > MAX_NODES {
        return Err(TreeError::TooManyNodes);
    }
    if !ALLOWED_TYPES.contains(&node.kind.as_str()) {
        return Err(TreeError::UnknownType(node.kind.clone()));
    }
    for (key, value) in &node.props {
        validate_value(value, key)?;
    }
    for child in &node.children {
        validate_node(child, depth + 1, count)?;
    }
    Ok(())
}

pub fn validate(tree: &RenderTree) -> Result<(), TreeError> {
    let encoded = serde_json::to_vec(tree).map_err(|_| TreeError::TooLarge)?;
    if encoded.len() > MAX_TREE_BYTES {
        return Err(TreeError::TooLarge);
    }
    let mut count = 0usize;
    for node in &tree.children {
        validate_node(node, 1, &mut count)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(kind: &str, props: Value, children: Vec<RenderNode>) -> RenderNode {
        RenderNode {
            id: 1,
            kind: kind.to_string(),
            props: props.as_object().cloned().unwrap_or_default(),
            children,
        }
    }

    #[test]
    fn accepts_a_typical_list_tree() {
        let tree = RenderTree {
            children: vec![node(
                "List",
                json!({"filtering": true}),
                vec![node(
                    "List.Item",
                    json!({
                        "title": "Hello",
                        "actions": {
                            "id": 2,
                            "type": "ActionPanel",
                            "props": {},
                            "children": [
                                {"id": 3, "type": "Action", "props": {"title": "Copy", "onAction": {"$fn": "3:onAction"}}, "children": []}
                            ]
                        }
                    }),
                    vec![],
                )],
            )],
        };
        validate(&tree).expect("valid tree");
    }

    #[test]
    fn rejects_unknown_node_type() {
        let tree = RenderTree {
            children: vec![node("Script", json!({}), vec![])],
        };
        assert_eq!(
            validate(&tree),
            Err(TreeError::UnknownType("Script".into()))
        );
    }

    #[test]
    fn rejects_invalid_handler_handles() {
        let tree = RenderTree {
            children: vec![node(
                "Action",
                json!({"onAction": {"$fn": "not-a-handle"}}),
                vec![],
            )],
        };
        assert!(matches!(
            validate(&tree),
            Err(TreeError::InvalidHandle(_))
        ));
    }

    #[test]
    fn rejects_unknown_encoded_values() {
        let tree = RenderTree {
            children: vec![node("Action", json!({"onAction": {"$evil": 1}}), vec![])],
        };
        assert!(matches!(
            validate(&tree),
            Err(TreeError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn rejects_oversized_strings() {
        let tree = RenderTree {
            children: vec![node(
                "Detail",
                json!({"markdown": "x".repeat(MAX_STRING + 1)}),
                vec![],
            )],
        };
        assert!(matches!(validate(&tree), Err(TreeError::ValueTooLarge(_))));
    }

    #[test]
    fn rejects_deep_trees() {
        let mut current = node("List.Item", json!({}), vec![]);
        for _ in 0..MAX_DEPTH + 2 {
            current = node("List.Section", json!({}), vec![current]);
        }
        let tree = RenderTree {
            children: vec![current],
        };
        assert_eq!(validate(&tree), Err(TreeError::TooDeep));
    }

    #[test]
    fn rejects_too_many_nodes() {
        let children = (0..MAX_NODES + 1)
            .map(|index| node("List.Item", json!({"id": index}), vec![]))
            .collect();
        let tree = RenderTree {
            children: vec![node("List", json!({}), children)],
        };
        assert_eq!(validate(&tree), Err(TreeError::TooManyNodes));
    }

    #[test]
    fn handler_id_format() {
        assert!(is_valid_handler_id("12:onAction"));
        assert!(is_valid_handler_id("7:onChange.0"));
        assert!(!is_valid_handler_id("12"));
        assert!(!is_valid_handler_id(":onAction"));
        assert!(!is_valid_handler_id("12:"));
        assert!(!is_valid_handler_id("12:on Action"));
        assert!(!is_valid_handler_id("a:onAction"));
    }
}
