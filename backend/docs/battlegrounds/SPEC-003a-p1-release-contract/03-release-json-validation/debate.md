# Battleground · Validate closed release JSON

## Context

D29 requires full validation before a local import can write to storage. The v1 contract accepts record arrays containing named JSON objects, rejects duplicate object members and record identities, and keeps reader content out of diagnostics. A release can omit valid content for later completion.

## Contender A · Deserialize closed typed records directly

Use Serde structures with `deny_unknown_fields` and bounded scalar conversions. Parse a single document, require end of input, then validate cross-record references and duplicate typed record identities. This path assigns field types, defaults and unknown-member rules in one place. Serde checks repeated known names as each structure is decoded, including names made equal by JSON escapes.

A derived struct visitor also accepts positional arrays for the same fields. For example, `{"cards":[["a",null]]}` can produce a typed card. The release contract requires an object with a named `card_key` field. This approach needs an explicit object-shape check.

## Contender B · Scan the full object tree with a duplicate-key visitor

Walk the raw JSON recursively and track decoded names per object. Once member uniqueness is established, run the typed Serde contract. This handles repeated members even if later schema versions add an open map. It has independent tracking logic, memory proportional to member names on the active path, and still needs strict shape validation for positional arrays in the typed decoder. Generic paths must filter hostile keys before recording diagnostics.

## Decision

Keep A as the typed decoder and add a streaming shape check restricted to the v1 object and array structure. The typed decoder already detects all permitted duplicate names and rejects unknown names. The added visitor runs after it, checks where JSON objects are required, skips scalar values, and avoids building a second document tree.

| Priority | Result |
| --- | --- |
| Security | Typed Serde rejects duplicate members, including escaped spellings, and stops before raw values reach diagnostics. The shape visitor rejects positional arrays. Typed map insertion also rejects duplicate record identities. Every byte receives a syntax check before storage can run. |
| Low technical debt | Typed records own membership, optionality and defaults. The shape visitor lists only structural members. A format change with an open object would need its own key validation. |
| Fast implementation | Serde and serde-path-to-error are already resolved in the workspace lockfile. Tests exercise both parsers through the public import entry point. The second pass uses bounded input and avoids a separate JSON tree. |

The import suite covers escaped duplicate members, unknown members, duplicate identities, unrecognized cross-record references, positionless record arrays, private error values and valid incomplete imports.
