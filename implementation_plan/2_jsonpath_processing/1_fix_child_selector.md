# Fix JSONPath Child Selector Placeholder

## Violation Description

**File**: [`packages/client/src/jsonpath/state_machine/engine/jsonpath_processing.rs:150`](../packages/client/src/jsonpath/state_machine/engine/jsonpath_processing.rs#L150)

**Current Issue**: 
```rust
// PLACEHOLDER VIOLATION
crate::jsonpath::ast::JsonSelector::Child { .. } => {
    // Property selectors will be handled when we encounter property names
    // This is a placeholder - implement actual child selector logic
    jsonpath_state.push_navigation_frame(
        PathSegment::Property(String::new()), // EMPTY PROPERTY NAME!
        false
    );
}
```

**Production Impact**:
- ❌ JSONPath expressions like `$.child.property` fail silently
- ❌ Incorrect navigation through JSON structures
- ❌ Missing data in streaming JSONPath scenarios

## Task Implementation

### 1. Complete Child Selector Implementation

**Replace placeholder with full implementation**:
```rust
crate::jsonpath::ast::JsonSelector::Child { key, .. } => {
    match key {
        JsonKey::Property(property_name) => {
            // Navigate to specific property with ACTUAL name
            jsonpath_state.push_navigation_frame(
                PathSegment::Property(property_name.clone()), // Real property name!
                true // Mark as active match
            );
            
            // Advance selector state machine
            if jsonpath_state.current_json_matches_property(property_name) {
                jsonpath_state.advance_selector_if_match();
                jsonpath_state.mark_match_found();
            }
        }
        JsonKey::Index(index_value) => {
            // Handle array index navigation
            jsonpath_state.push_navigation_frame(
                PathSegment::Index(*index_value),
                true
            );
            
            if jsonpath_state.current_json_matches_index(*index_value) {
                jsonpath_state.advance_selector_if_match();
                jsonpath_state.mark_match_found();
            }
        }
        JsonKey::Wildcard => {
            // Wildcard selector - match any child
            jsonpath_state.push_navigation_frame(
                PathSegment::Wildcard,
                true
            );
            jsonpath_state.set_wildcard_mode(true);
            jsonpath_state.advance_selector_if_match();
        }
    }
}
```

### 2. Implement Required State Machine Methods

**Add missing methods to JsonPathState**:
```rust
impl JsonPathState {
    /// Check if current JSON context matches a specific property name
    pub fn current_json_matches_property(&self, property_name: &str) -> bool {
        match &self.current_json_context {
            JsonContext::Object(obj) => obj.contains_key(property_name),
            JsonContext::Array(_) => false,
            JsonContext::Value(serde_json::Value::Object(obj)) => obj.contains_key(property_name),
            _ => false,
        }
    }
    
    /// Check if current JSON context matches a specific array index
    pub fn current_json_matches_index(&self, index: usize) -> bool {
        match &self.current_json_context {
            JsonContext::Array(arr) => index < arr.len(),
            JsonContext::Value(serde_json::Value::Array(arr)) => index < arr.len(),
            _ => false,
        }
    }
    
    /// Mark that a match has been found at current position
    pub fn mark_match_found(&mut self) {
        self.match_found = true;
        self.match_position = Some(self.current_position.clone());
    }
    
    /// Set wildcard matching mode
    pub fn set_wildcard_mode(&mut self, enabled: bool) {
        self.wildcard_mode = enabled;
    }
    
    /// Advance selector state machine if current context matches
    pub fn advance_selector_if_match(&mut self) {
        if self.match_found {
            self.selector_index += 1;
            if self.selector_index >= self.compiled_expression.selectors.len() {
                self.evaluation_complete = true;
            }
        }
    }
}
```

### 3. Add JsonKey and PathSegment Types

**Ensure proper type definitions exist**:
```rust
#[derive(Debug, Clone)]
pub enum JsonKey {
    Property(String),
    Index(usize),
    Wildcard,
}

#[derive(Debug, Clone)]
pub enum PathSegment {
    Property(String),
    Index(usize),
    Wildcard,
    Root,
}

#[derive(Debug, Clone)]
pub struct NavigationFrame {
    pub segment: PathSegment,
    pub is_active: bool,
    pub match_count: usize,
}

impl JsonPathState {
    /// Push navigation frame onto the path stack
    pub fn push_navigation_frame(&mut self, segment: PathSegment, is_active: bool) {
        self.navigation_stack.push(NavigationFrame {
            segment,
            is_active,
            match_count: 0,
        });
    }
}
```

### 4. Implement JSON Context Navigation

**Add context switching for child navigation**:
```rust
impl JsonPathState {
    /// Navigate to child property in current JSON context
    pub fn navigate_to_property(&mut self, property_name: &str) -> JsonPathResult<()> {
        match &mut self.current_json_context {
            JsonContext::Object(obj) => {
                if let Some(value) = obj.get(property_name) {
                    self.current_json_context = JsonContext::Value(value.clone());
                    self.current_position.push(PathSegment::Property(property_name.to_string()));
                    Ok(())
                } else {
                    Err(JsonPathError::PropertyNotFound(property_name.to_string()))
                }
            }
            JsonContext::Value(serde_json::Value::Object(obj)) => {
                if let Some(value) = obj.get(property_name) {
                    self.current_json_context = JsonContext::Value(value.clone());
                    self.current_position.push(PathSegment::Property(property_name.to_string()));
                    Ok(())
                } else {
                    Err(JsonPathError::PropertyNotFound(property_name.to_string()))
                }
            }
            _ => Err(JsonPathError::InvalidContext("Cannot navigate to property from non-object context".to_string())),
        }
    }
    
    /// Navigate to array index in current JSON context
    pub fn navigate_to_index(&mut self, index: usize) -> JsonPathResult<()> {
        match &mut self.current_json_context {
            JsonContext::Array(arr) => {
                if index < arr.len() {
                    self.current_json_context = JsonContext::Value(arr[index].clone());
                    self.current_position.push(PathSegment::Index(index));
                    Ok(())
                } else {
                    Err(JsonPathError::IndexOutOfBounds(index, arr.len()))
                }
            }
            JsonContext::Value(serde_json::Value::Array(arr)) => {
                if index < arr.len() {
                    self.current_json_context = JsonContext::Value(arr[index].clone());
                    self.current_position.push(PathSegment::Index(index));
                    Ok(())
                } else {
                    Err(JsonPathError::IndexOutOfBounds(index, arr.len()))
                }
            }
            _ => Err(JsonPathError::InvalidContext("Cannot navigate to index from non-array context".to_string())),
        }
    }
}
```

### 5. Add Error Types

**Extend JsonPathError for new scenarios**:
```rust
#[derive(Debug, Clone)]
pub enum JsonPathError {
    PropertyNotFound(String),
    IndexOutOfBounds(usize, usize),
    InvalidContext(String),
    ParseError(String),
    Timeout(Duration),
    Cancelled,
}
```

## Success Criteria

✅ **Property navigation**: `$.child.property` expressions work correctly
✅ **Index navigation**: `$.array[0]` expressions handle array access
✅ **Wildcard support**: `$.*` expressions match any child
✅ **State tracking**: Proper navigation frame management
✅ **Error handling**: Graceful handling of missing properties/invalid indices
✅ **Context switching**: Correct JSON context updates during navigation

## Dependencies

**Prerequisites**: 
- Milestone 0 completed (HTTP protocols for chunk processing)

**Can run parallel with**:
- Task 0 (evaluator blocking fix)

**Enables**:
- Complex JSONPath expression evaluation
- Proper streaming JSONPath data extraction

## Testing Verification

```rust
#[cfg(test)]
mod child_selector_tests {
    use super::*;

    #[tokio::test]
    async fn test_property_child_selector() {
        let json = serde_json::json!({
            "user": {
                "name": "Alice",
                "age": 30
            }
        });
        
        let expression = compile_jsonpath("$.user.name").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await.unwrap();
        
        // Should extract "Alice"
        assert_eq!(result, serde_json::Value::String("Alice".to_string()));
    }

    #[tokio::test]
    async fn test_index_child_selector() {
        let json = serde_json::json!({
            "users": ["Alice", "Bob", "Charlie"]
        });
        
        let expression = compile_jsonpath("$.users[1]").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await.unwrap();
        
        // Should extract "Bob" (index 1)
        assert_eq!(result, serde_json::Value::String("Bob".to_string()));
    }

    #[tokio::test]
    async fn test_wildcard_child_selector() {
        let json = serde_json::json!({
            "user1": {"name": "Alice"},
            "user2": {"name": "Bob"},
            "user3": {"name": "Charlie"}
        });
        
        let expression = compile_jsonpath("$.*.name").unwrap();
        let results = evaluate_jsonpath_multi(&expression, &json).await.unwrap();
        
        // Should extract all names
        assert_eq!(results.len(), 3);
        assert!(results.contains(&serde_json::Value::String("Alice".to_string())));
        assert!(results.contains(&serde_json::Value::String("Bob".to_string())));
        assert!(results.contains(&serde_json::Value::String("Charlie".to_string())));
    }

    #[tokio::test]
    async fn test_nested_child_selectors() {
        let json = serde_json::json!({
            "company": {
                "departments": [
                    {
                        "name": "Engineering",
                        "employees": [
                            {"name": "Alice", "role": "Developer"},
                            {"name": "Bob", "role": "Manager"}
                        ]
                    }
                ]
            }
        });
        
        let expression = compile_jsonpath("$.company.departments[0].employees[*].name").unwrap();
        let results = evaluate_jsonpath_multi(&expression, &json).await.unwrap();
        
        assert_eq!(results.len(), 2);
        assert!(results.contains(&serde_json::Value::String("Alice".to_string())));
        assert!(results.contains(&serde_json::Value::String("Bob".to_string())));
    }

    #[tokio::test]
    async fn test_error_handling() {
        let json = serde_json::json!({"user": {"name": "Alice"}});
        
        // Test missing property
        let expression = compile_jsonpath("$.user.missing_property").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await;
        assert!(matches!(result, Err(JsonPathError::PropertyNotFound(_))));
        
        // Test invalid array index
        let json = serde_json::json!({"items": ["a", "b"]});
        let expression = compile_jsonpath("$.items[5]").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await;
        assert!(matches!(result, Err(JsonPathError::IndexOutOfBounds(5, 2))));
    }
}
```

## File References

- **Fix Location**: [`packages/client/src/jsonpath/state_machine/engine/jsonpath_processing.rs:150`](../packages/client/src/jsonpath/state_machine/engine/jsonpath_processing.rs#L150)
- **AST Types**: [`packages/client/src/jsonpath/ast/mod.rs`](../packages/client/src/jsonpath/ast/mod.rs)
- **State Machine**: [`packages/client/src/jsonpath/state_machine/mod.rs`](../packages/client/src/jsonpath/state_machine/mod.rs)
- **Error Types**: [`packages/client/src/jsonpath/errors.rs`](../packages/client/src/jsonpath/errors.rs)