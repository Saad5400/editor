# 0069 — Room passes after a permission change

## Context

The application can change a collaborator’s role while that person has several tabs open. A browser notification can be delayed or missed. Changing the seats of connected tabs also leaves a window during which a previously issued pass could admit the user again.

## Decision

The application signs room passes with the document’s access generation, using `v2:<epoch>` as the first line of the signed message described in ADR 0023. The private application API uses its own v1 passes. An existing room at generation zero accepts the original v1 format for compatibility. An application using revocation must issue generation-bound passes before changing permissions.

An authenticated application calls `restrict` after a permission change. The room advances the generation under its lock, changes affected seats to reader and, for a removal, disconnects the matching peers. Every future connection, including reconnects from another tab, needs the new generation. Other collaborators already working in the room continue uninterrupted.

The generation is stored beside the document directory. Closing a room, restarting the process, or replacing the document contents must preserve it. Storage backups and restores must include the access files. Restoring older access metadata while old credentials are valid requires rotating the signing secret.

## Trade-offs

Changing the generation for the whole document avoids retaining a user-level revocation list. A collaborator connecting during the change may have to request a fresh pass. The application reads the generation before its final permission check. The server cannot retract a copy of the document that a browser has already received.

The room tests cover stale credentials, role changes, multiple connections, restarts and document replacement. CLM exercises the application API and the actual browser connection client together.
