# SPEC-FA02: Knowledge releases in the admin app

- Status: Approved by the owner and verified locally, 2026-12-14
- Interface: [Admin API v0.4.0](../../docs/api/admin/openapi.yaml), knowledge routes
- Depends on the [FA01 admin shell and login](SPEC-FA01-master-data-editor.md) and the locally verified SPEC-003c API.

## Goal

The owner and reader can upload a complete release JSON, review its readiness, record confirmations and download the stored content. The owner can publish a ready release or switch back to a previously published one. Start with local D1 so the owner can review `gemini-draft-v0-3` when its JSON is assembled.

## Screens

Add `คลังความรู้` to the admin navigation. `/knowledge-releases/` lists the release ID, state, revision, and active marker. The view at `/knowledge-releases/?id=<release_id>` shows the release details and readiness counts for complete, missing, and unconfirmed fields. Show each issue with its `record` and `field`. Use the existing Thai UI, session handling, and environment badge. Both URLs use the same static page.

## Actions

| Action | Behavior |
| --- | --- |
| Upload a new draft | Select a JSON file and enter its release ID. An optional source release carries over confirmation evidence for unchanged fields. Send `PUT /v1/admin/knowledge/releases/{id}` with the complete JSON and optional `source` query parameter. The API checks that the body ID matches the path. |
| Replace a draft | Use the selected draft ID and send its displayed revision in the `revision` query parameter. The API preserves confirmation evidence only for unchanged fields. |
| Submit or reopen | Send the displayed revision to `/submit` or `/reopen`. A draft goes into review. A release in review returns to draft so its content can be replaced. |
| Record confirmations | For a release in review, choose one or more groups (`love`, `work`, `money`, `life`, `rules`) or enter record identifiers. Card names, status labels, and templates use individual records. Send the selection, displayed revision, and `review_ref` to `/confirmations`. Require at least one selection and a nonempty review reference of at most 128 UTF-8 bytes without control characters. Recheck readiness after saving. |
| Download | Use `/content` and save its `release` object as a JSON file that can be uploaded again. |
| Delete | Allow deletion of a draft after a confirmation dialog names it. Send the displayed `revision` query parameter. |
| Publish or roll back | Show these controls to `owner` only. Publish targets a release in review. Rollback selects a previously published release. The confirmation dialog shows the environment, current active release, and target. Send the active release ID and generation shown in the dialog as `active`, plus the displayed target `revision` for publish. |

The file limit is 2,097,152 bytes. Check the selected file size and ensure it parses as a JSON object before upload. Send the checked JSON text as the request body so the size check applies to what goes over the wire. The API validates release content. Show validation diagnostics as schema paths, for example `input/base_rows/0/score`.

Disable the action while its request is pending. Refresh the list and detail from the API after a successful write. For a stale revision or active release (`409 CONFLICT`), show the conflict and offer to reload. Require the user to review the refreshed state and submit again. For `409 RELEASE_NOT_READY`, show the report from `details.readiness`. Render messages as plain text and include the request ID where available.

## Gemini draft

[D59](../../backend/docs/decisions/D59.md) allows the owner to confirm `gemini-draft-v0-3` in local D1 and staging while reader review is pending. Show that status on the release and provide the reference `ai-draft-gemini-v0.3; owner-approved; reader review pending` for the owner to use in the normal confirmation form. Activation controls for this release are available in local and staging. Production publication requires a separate owner decision. Keep the draft outputs, assembled JSON, and review sheets in the private knowledge-prep folder.

## Acceptance

- `npm run typecheck`, `npm test`, and `npm run build` pass.
- `npm run e2e:local` against the local admin Worker exercises creation, replacement, download, submit, reopen, selected confirmation, publication, rollback, and draft deletion using synthetic releases. Verify that an admin can review releases and only the owner can publish or roll back. Restore the local D1 state after the run.
- Verify the browser shows a record path for an invalid upload, explains why a release is unready, and asks for a reload when the revision or active release has changed. Verify that refreshing a release detail URL opens the same release.
- Once the private Gemini JSON has been assembled, use it for a local upload and readiness review with the owner.

## Local result

The static build includes `/knowledge-releases/`. Chrome against the local Worker exercised upload diagnostics, exact upload text, draft replacement, download, a detail reload, submit and reopen, selected confirmations, owner publication and rollback, stale revision and active release recovery, and draft deletion. The original local D1 state matched its pre-test fingerprint afterward. The end-to-end run used synthetic releases. The Gemini review is pending assembly of its private release JSON.
