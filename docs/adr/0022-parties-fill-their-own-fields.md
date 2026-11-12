# 0022 — A party fills its own fields and nothing else

Status: accepted, 2026-11-12. Source: the old application's signing page, where a party may type only into the fields given to it (`participant_id` on a variable), and the core's rule that who may do what is decided where commits are ordered (ADR 0003), not in the editor of whoever asks.

## Decisions

1. Who may fill a field is a policy, checked on every operation by the server and by the party's own
   editor alike — never a mode of the screen. The field plugin says what filling is (`field::fills`):
   one operation that changes, on characters that are all fields of the party, only what they are
   filled with (`field-value`) and the words they show for it (`field-shown`), each either taken
   away or words of the length a command would take, without signs that steer. An operation that
   also touches another party's field, nobody's field, a letter, or a character the document does
   not have, is not filling.
2. The product seats actors (`Seats` in `ed-product-clm`): those who write the contract have the
   core's roles (`Rules`); an actor seated as a party fills that party's fields and does nothing
   else, whatever role the rules would give it. A party is known by the name the fields carry
   (`field-party`), which the application chooses.
3. A party cannot change who fills a field, a field's name, kind, box or place, nor write or erase
   anything: the contract a party signs is the contract it was sent.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3 | `a_party_seated_to_sign_fills_its_own_fields_and_nothing_else` in `products/clm/tests/pages.rs`; `tools/mutants/seats.py` |

## Not built yet

The server seating those the application vouches for (it lets everyone do everything), a field
that may no longer be changed once the party has signed, what a field may be filled with by its kind
(a date that is a date, a picture's address the server knows), a party's view that shows only its
own fields as waiting, fields a writer fills for a party.
