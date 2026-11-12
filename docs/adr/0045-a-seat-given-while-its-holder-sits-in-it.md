# 0045 — A seat is given, or taken away, while its holder is in the room

Status: accepted, 2026-11-12. Source: what CLM does at a contract's turning points — sent for review, signed, withdrawn: from that moment some people may no longer write, others may. A seat was only read from a pass when someone came into the room (ADR 0017), so whoever sat there kept writing until their connection happened to drop.

## Decisions

1. The application tells the server: `Hub::reseat(doc, pass, who, seat)`, over HTTP
   `POST /v1/docs/<doc>/seats` with `{"seat": "...", "who": "..."}` — everyone the application
   names `who`, or with nobody named everyone who ever sat in the document. Only a pass in a seat
   that keeps documents may; the seat must be one the product knows.
2. The server's own rule changes at once: it is asked per actor (ADR 0017), and every actor of
   those people holds the new seat from that moment, stored with the document, so also after the
   server starts again. A pass shown later says otherwise if the application wants it to.
3. Those in the room are told (a message of their own, `SEAT`): their editor allows from then on
   what the new seat allows and refuses the rest at once (`Session::seat_as`, the engine's
   `reseat`), the page learns it (`link.seat`, `link.onSeat`, the element's `seat` event), and a
   user moved into or out of a suggester's seat starts or stops suggesting.
4. A page that takes no notice gains nothing: what it still sends is refused by the server as a
   reader's writing always was, and it is told so.
5. Coming back after a cut connection, a page is told its seat as before; if it is another, the
   editor is told the same way.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–4 | `a_seat_is_taken_away_while_its_holder_sits_in_it` in `bindings/server/tests/rooms.rs` |
| 1, 3, 4 | three checks in `cargo xtask sync-test`: a real page stops writing at once and writes again when given its seat back |
| 1 | `integrations/clm/php/check.php` against a running server |
| 1–3 | planted bugs: `tools/mutants/reseat.py` |

## Not built yet

- A pass good once only, and two secrets at a time while one is replaced.
- Telling a page *why* its seat changed (the application knows; it can say so itself).
