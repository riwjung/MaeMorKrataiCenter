# Customer 3+1 reading API

Load `GET /v1/reading-options`. The active release supplies supported category and question-type pairs and relationship statuses. The reviewed catalog supplies eligible suggestions. An active release is required for a new reading, and typed questions require approved launch evidence.

Send one `suggestion_id` or `question_text` to `POST /v1/readings/intake` with a Turnstile proof. The response gives an action and may give a pre-draw confirmation ID and session bearer. Keep the bearer within the initiating browser. Use the server's `release_generation` and the selected category, question type and applicable relationship status in `POST /v1/readings`, with the bearer in `Authorization`. Follow a request to reselect, reconfirm or rescreen before opening cards.

A new start returns `201`. An authorized matching replay returns `200` with the same reading ID. Use `GET /v1/readings/{id}` to retrieve the saved state. `POST /v1/readings/{id}/expansion` opens the fourth card once and returns its advice target when the result refers to a prior position. `DELETE /v1/readings/{id}` removes the reading and private trace. Reading access expires 30 days after the first draw. Use the bearer on all three saved-reading operations. Invalid IDs and inaccessible readings return the shared JSON `404 NOT_FOUND` with `ไม่พบคำอ่านนี้`.

Responses carry plain Thai copy and `Cache-Control: no-store`. A lost bearer has no recovery flow. Calculation details use the owner access boundary in SPEC-003c. The shared client OpenAPI defines the exact response fields. [Client OpenAPI](../../../../docs/api/client/openapi.yaml) · [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md)
