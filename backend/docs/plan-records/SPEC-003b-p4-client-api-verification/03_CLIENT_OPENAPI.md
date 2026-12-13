---
model: sonnet
effort: medium
reason: "Describe the implemented customer API and preserve the existing client definitions."
---

# Client OpenAPI

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply each patch from the project root with `git apply --check`, then `git apply`. Run commands from `backend/`. Use the standards commands in the overview after green.

## Harness and tests

Use Ruby's standard YAML parser for the contract check. Save this exact command for red and green.

```sh
ruby -ryaml - ../docs/api/client/openapi.yaml <<'RUBY'
contract = YAML.load_file(ARGV.fetch(0))
abort "customer reading contract version" unless contract.dig("info", "version") == "0.3.0"

operations = {
  "/v1/reading-options" => %w[get],
  "/v1/readings/intake" => %w[post],
  "/v1/readings" => %w[post],
  "/v1/readings/{id}" => %w[get delete],
  "/v1/readings/{id}/expansion" => %w[post]
}
operations.each do |path, methods|
  methods.each do |method|
    abort "missing operation #{path} #{method}" unless contract.dig("paths", path, method)
  end
end
%w[/v1/readings /v1/readings/intake].each do |path|
  abort "missing write limit on #{path}" unless contract.dig("paths", path, "post", "responses", "413")
end
proof_header = contract.dig("paths", "/v1/readings/intake", "post", "parameters").find do |parameter|
  parameter["in"] == "header" && parameter["name"] == "CF-Turnstile-Response"
end
abort "missing required Turnstile header" unless proof_header && proof_header["required"]
schema = contract.dig("components", "schemas", "SavedCustomerReading")
target = schema.dig("properties", "expansion", "anyOf", 0, "properties", "advice_target", "enum")
abort "missing advice target" unless target == ["past", "present", "future", nil]
puts "six reading operations"
RUBY
```

## Red

Run the command above. It exits with `customer reading contract version` before this task.

## Implementation

```diff
diff --git a/docs/api/client/openapi.yaml b/docs/api/client/openapi.yaml
index 2e784ea..57c0417 100644
--- a/docs/api/client/openapi.yaml
+++ b/docs/api/client/openapi.yaml
@@ -1,17 +1,22 @@
 openapi: 3.1.0
 info:
   title: MaeMorKratai Client Backend API
-  version: 0.2.1
+  version: 0.3.0
   description: |
-    Public, read-only contract for backend-client.
+    Public client contract for master data and anonymous 3+1 readings.
 
     - SPEC-001: `/health`.
     - SPEC-002: master data that used to be bundled in `frontend-client`
       (`reading-cards.json`, `daily-cards.json`, `public/cards/v3/manifest.json`,
       and the constants in `src/lib/reading.ts`).
 
-    **Read only.** Every endpoint here is `GET`. Customers are anonymous; there
-    is no auth. Writes happen only through the admin API (`docs/api/admin/`).
+    **3+1 readings.** Submit one predefined suggestion ID or one typed question to
+    intake with Turnstile. Confirm the current options to create a reading. A
+    session bearer from intake authorizes confirmation, retrieval, expansion and
+    deletion. Every reading response uses `Cache-Control: no-store`. The server
+    retains results for 30 days from the first draw and accepts early deletion.
+    Question text for typed intake is transient. Reading copy is plain Thai text.
+    Master-data editing belongs to the admin API (`docs/api/admin/`).
 
     **Caching (D05).** Successful master-data responses carry
     `Cache-Control: public, max-age=600`. An admin edit can take **up to 10 minutes**
@@ -38,9 +43,9 @@ info:
     **Plain text.** All text fields are plain text (newlines allowed). Render as text,
     never as HTML.
 
-    **Errors.** An unknown path returns 404 whatever the method. POST, PUT, PATCH or
-    DELETE on a known path returns 405 with an `Allow` header listing the accepted
-    methods. Both use the error envelope and `Cache-Control: no-store` (D12).
+    **Errors.** An unknown path returns 404. An unsupported method on a known
+    path returns 405 and `Allow` (D12). Error envelopes and reading responses use
+    `Cache-Control: no-store`. OPTIONS uses the configured origin policy.
 servers:
   - url: http://127.0.0.1:8788
     description: Local Wrangler dev
@@ -146,7 +151,483 @@ paths:
           $ref: "#/components/responses/RateLimited"
         "503":
           $ref: "#/components/responses/Unavailable"
+  /v1/reading-options:
+    get:
+      tags: ["readings"]
+      operationId: "getReadingOptions"
+      summary: "Load active release options."
+      responses:
+        "200":
+          description: "Current reading options."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ReadingOptionsV1"
+        "403":
+          description: "Origin or required verification rejected."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "429":
+          description: "Rate limit reached."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "503":
+          description: "Reading service unavailable."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+  /v1/readings/intake:
+    post:
+      tags: ["readings"]
+      operationId: "screenReadingQuestion"
+      summary: "Screen a new question."
+      responses:
+        "200":
+          description: "Processed intake action."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ReadingIntakeOutcome"
+        "400":
+          description: "Malformed JSON."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "413":
+          description: "Request body exceeds 32 KiB."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "403":
+          description: "Origin or required verification rejected."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "429":
+          description: "Rate limit reached."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "503":
+          description: "Reading service unavailable."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+      requestBody:
+        required: true
+        content:
+          "application/json":
+            schema:
+              $ref: "#/components/schemas/ReadingIntakeRequest"
+      parameters:
+        -
+          name: "CF-Turnstile-Response"
+          in: "header"
+          required: true
+          schema:
+            type: "string"
+          description: "Required before a new question can be screened."
+  /v1/readings:
+    post:
+      tags: ["readings"]
+      operationId: "startReading"
+      summary: "Confirm choices and open the baseline."
+      responses:
+        "201":
+          description: "Newly committed reading."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+            Location:
+              schema:
+                type: "string"
+              description: "Path of the saved reading."
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/SavedCustomerReading"
+        "200":
+          description: "Authorized replay of the existing reading."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/SavedCustomerReading"
+        "400":
+          description: "Malformed confirmation."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "413":
+          description: "Request body exceeds 32 KiB."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "404":
+          description: "Confirmation inaccessible."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "409":
+          description: "New choices or fresh screening required, or committed choices conflict."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                oneOf:
+                  -
+                    $ref: "#/components/schemas/ReadingConfirmationAction"
+                  -
+                    $ref: "#/components/schemas/ErrorEnvelope"
+        "403":
+          description: "Origin or required verification rejected."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "429":
+          description: "Rate limit reached."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "503":
+          description: "Reading service unavailable."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+      security:
+        -
+          ReadingBearer: []
+      requestBody:
+        required: true
+        content:
+          "application/json":
+            schema:
+              $ref: "#/components/schemas/ReadingConfirmRequest"
+  /v1/readings/{id}:
+    parameters:
+      -
+        in: "path"
+        name: "id"
+        required: true
+        schema:
+          type: "string"
+          pattern: "^[A-Za-z0-9_-]{22}$"
+    get:
+      tags: ["readings"]
+      operationId: "getReading"
+      summary: "Retrieve the authorized reading."
+      responses:
+        "200":
+          description: "Saved reading."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/SavedCustomerReading"
+        "404":
+          description: "Reading inaccessible."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "403":
+          description: "Origin or required verification rejected."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "429":
+          description: "Rate limit reached."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "503":
+          description: "Reading service unavailable."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+      security:
+        -
+          ReadingBearer: []
+    delete:
+      tags: ["readings"]
+      operationId: "deleteReading"
+      summary: "Delete the authorized reading."
+      responses:
+        "204":
+          description: "Reading deleted."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+        "404":
+          description: "Reading inaccessible."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "403":
+          description: "Origin or required verification rejected."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "429":
+          description: "Rate limit reached."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "503":
+          description: "Reading service unavailable."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+      security:
+        -
+          ReadingBearer: []
+  /v1/readings/{id}/expansion:
+    parameters:
+      -
+        in: "path"
+        name: "id"
+        required: true
+        schema:
+          type: "string"
+          pattern: "^[A-Za-z0-9_-]{22}$"
+    post:
+      tags: ["readings"]
+      operationId: "expandReading"
+      summary: "Open or return the saved fourth card."
+      responses:
+        "200":
+          description: "Saved reading and fourth-card outcome."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/SavedCustomerReading"
+        "404":
+          description: "Reading inaccessible."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "409":
+          description: "Baseline knowledge is unavailable."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "403":
+          description: "Origin or required verification rejected."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "429":
+          description: "Rate limit reached."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+        "503":
+          description: "Reading service unavailable."
+          headers:
+            Cache-Control:
+              schema:
+                type: "string"
+                const: "no-store"
+          content:
+            "application/json":
+              schema:
+                $ref: "#/components/schemas/ErrorEnvelope"
+      security:
+        -
+          ReadingBearer: []
 components:
+  securitySchemes:
+    ReadingBearer:
+      type: http
+      scheme: bearer
   headers:
     PublicCache:
       description: Always `public, max-age=600` on 200 (D05). Edits may take up to 10 minutes to show.
@@ -475,3 +956,231 @@ components:
           description: Love statuses with the label for each screen, in 3-card (`reading.ts`) order. `DailyCardsDocument.love_statuses` uses the daily order.
           items:
             $ref: "#/components/schemas/LoveStatus"
+    ReadingPair:
+      type: "object"
+      additionalProperties: false
+      required: ["category", "question_type"]
+      properties:
+        category:
+          type: "string"
+          enum: ["love", "work", "money", "life"]
+        question_type:
+          type: "string"
+          enum: ["direction", "clarify", "commitment", "breakup", "reconcile", "contact", "feelings", "outcome"]
+    CustomerReadingSelection:
+      type: "object"
+      additionalProperties: false
+      required: ["category", "question_type"]
+      properties:
+        category:
+          type: "string"
+          enum: ["love", "work", "money", "life"]
+        question_type:
+          type: "string"
+          enum: ["direction", "clarify", "commitment", "breakup", "reconcile", "contact", "feelings", "outcome"]
+        relationship_status:
+          anyOf:
+            -
+              type: "string"
+              pattern: "^[a-z0-9_-]{1,64}$"
+            -
+              type: "null"
+    ReadingOptionsV1:
+      type: "object"
+      additionalProperties: false
+      required: ["release_generation", "supported_pairs", "relationship_statuses", "suggestions"]
+      properties:
+        release_generation:
+          type: "integer"
+          minimum: 1
+          maximum: 9007199254740991
+        supported_pairs:
+          type: "array"
+          items:
+            $ref: "#/components/schemas/ReadingPair"
+        relationship_statuses:
+          type: "array"
+          items:
+            type: "object"
+            additionalProperties: false
+            required: ["key", "label"]
+            properties:
+              key:
+                type: "string"
+                pattern: "^[a-z0-9_-]{1,64}$"
+              label:
+                type: "string"
+        suggestions:
+          type: "array"
+          items:
+            type: "object"
+            additionalProperties: false
+            required: ["id", "text", "pair"]
+            properties:
+              id:
+                type: "string"
+                pattern: "^[a-z0-9_-]{1,64}$"
+              text:
+                type: "string"
+              pair:
+                $ref: "#/components/schemas/ReadingPair"
+    ReadingIntakeRequest:
+      type: "object"
+      additionalProperties: false
+      properties:
+        suggestion_id:
+          type: ["string", "null"]
+        question_text:
+          type: ["string", "null"]
+      description: "Send one source. Typed questions have a 300 Unicode code point cap after trimming. The API returns a corrective intake outcome for invalid source selection or text."
+    ReadingIntakeOutcome:
+      type: "object"
+      additionalProperties: false
+      required: ["action", "reason", "message", "options", "recommendation", "confirmation"]
+      properties:
+        action:
+          type: "string"
+          enum: ["proceed", "select_again", "revise", "stop"]
+        reason:
+          type: "string"
+          enum: ["ready", "select_classification", "select_relationship_status", "choose_source", "correct_text", "suggestion_unavailable", "screening_changed", "typed_disabled", "self_harm", "out_of_scope", "equivocal", "multiple_questions", "direct_comparison", "safety_unavailable"]
+        message:
+          type: "string"
+        options:
+          anyOf:
+            -
+              $ref: "#/components/schemas/ReadingOptionsV1"
+            -
+              type: "null"
+        recommendation:
+          anyOf:
+            -
+              $ref: "#/components/schemas/ReadingPair"
+            -
+              type: "null"
+        confirmation:
+          anyOf:
+            -
+              type: "object"
+              additionalProperties: false
+              required: ["intake_id", "bearer", "expires_at"]
+              properties:
+                intake_id:
+                  type: "string"
+                  pattern: "^[A-Za-z0-9_-]{22}$"
+                bearer:
+                  type: "string"
+                  pattern: "^[A-Za-z0-9_-]{43}$"
+                  description: "Treat as a secret. Send it in Authorization."
+                expires_at:
+                  type: "integer"
+                  minimum: 0
+                  description: "UTC epoch seconds."
+            -
+              type: "null"
+    ReadingConfirmRequest:
+      type: "object"
+      additionalProperties: false
+      required: ["intake_id", "release_generation", "selection"]
+      properties:
+        intake_id:
+          type: "string"
+          pattern: "^[A-Za-z0-9_-]{22}$"
+        release_generation:
+          type: "integer"
+          minimum: 1
+          maximum: 9007199254740991
+        selection:
+          $ref: "#/components/schemas/CustomerReadingSelection"
+    ReadingConfirmationAction:
+      type: "object"
+      additionalProperties: false
+      required: ["action", "reason", "options"]
+      properties:
+        action:
+          type: "string"
+          enum: ["select_again", "reconfirm", "rescreen"]
+        reason:
+          type: "string"
+          enum: ["pair_unavailable", "suggestion_unavailable", "select_relationship_status", "release_changed", "screening_changed"]
+        options:
+          anyOf:
+            -
+              $ref: "#/components/schemas/ReadingOptionsV1"
+            -
+              type: "null"
+    DrawnReadingCard:
+      type: "object"
+      additionalProperties: false
+      required: ["card_key", "position", "display_name"]
+      properties:
+        card_key:
+          type: "string"
+          pattern: "^[a-z0-9_-]{1,64}$"
+        position:
+          type: "string"
+          enum: ["past", "present", "future", "expansion"]
+        display_name:
+          type: "string"
+    ReadingStageText:
+      type: "object"
+      additionalProperties: false
+      required: ["status", "text_th"]
+      properties:
+        status:
+          type: "string"
+          enum: ["answered", "needs_owner"]
+        text_th:
+          type: "array"
+          items:
+            type: "string"
+    SavedCustomerReading:
+      type: "object"
+      additionalProperties: false
+      required: ["id", "release_id", "selection", "started_at", "expires_at", "baseline", "expansion"]
+      properties:
+        id:
+          type: "string"
+          pattern: "^[A-Za-z0-9_-]{22}$"
+        release_id:
+          type: "string"
+          pattern: "^[a-z0-9_-]{1,64}$"
+        selection:
+          $ref: "#/components/schemas/CustomerReadingSelection"
+        started_at:
+          type: "integer"
+          minimum: 0
+          description: "UTC epoch seconds."
+        expires_at:
+          type: "integer"
+          minimum: 0
+          description: "UTC epoch seconds."
+        baseline:
+          type: "object"
+          additionalProperties: false
+          required: ["cards", "result"]
+          properties:
+            cards:
+              type: "array"
+              items:
+                $ref: "#/components/schemas/DrawnReadingCard"
+              minItems: 3
+              maxItems: 3
+            result:
+              $ref: "#/components/schemas/ReadingStageText"
+        expansion:
+          anyOf:
+            -
+              type: "object"
+              additionalProperties: false
+              required: ["card", "result", "advice_target"]
+              properties:
+                card:
+                  $ref: "#/components/schemas/DrawnReadingCard"
+                result:
+                  $ref: "#/components/schemas/ReadingStageText"
+                advice_target:
+                  enum: ["past", "present", "future", null]
+                  description: "Position connected to the fourth card's advice, when applicable."
+            -
+              type: "null"
```

## Green

Run the same command. It prints `six reading operations`. Run `cargo test --locked -p backend-client` to check existing HTTP assertions.
