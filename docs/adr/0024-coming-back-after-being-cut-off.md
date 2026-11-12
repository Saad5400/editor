# 0024 — Coming back after the connection is cut

Status: accepted, 2026-11-12. Source: ADR 0013 left "coming back after being cut off" open: a page whose connection dropped had to be loaded again, and what it had written and not yet heard confirmed was lost. The core was built for this from the start (ADR 0003): the sequencer answers a transaction sent twice with its first commit, keeps what each actor last had committed, and a replica can be told what it missed or start again from a snapshot with its own work replayed.

## Decisions

1. A client whose connection was cut comes back as the actor it was, saying the number of the last
   commit it has. The server answers with the commits after it — or, when the room was closed over
   them and the document stored whole, with the document as it stands and the last transaction of
   that actor it had taken. The answer and the client's place in the room are made in one step, so no
   commit is handed over twice or missed between them.
2. Then the client sends again everything of its own the server has not confirmed
   (`Session::unconfirmed`). The server commits each transaction once: one it had committed before
   the cut is answered silently and handed to nobody a second time.
3. After starting again from a snapshot, what is still queued counts as made on the state handed
   over (`Replica::reset`): the server does not take it for the work of someone behind its last
   checkpoint.
4. The door is the same as on first coming in (ADR 0023): a pass, for who was that actor before.
   The shell asks the application for a fresh pass each time (`join(url, doc, pass)` takes a
   function), since a pass is good for a while only. Turned away, it stops trying and says so.
5. The shell tries again by itself, first after 300 ms and then twice as long each time up to five
   seconds, and says `away` and `live` as the connection goes and comes (`link.onState`). While away
   the user goes on writing; nothing is sent and nothing is lost.
6. Nobody comes back as a new actor, nor with commits the server never made.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1–3, 6 | `one_whose_connection_was_cut_comes_back_and_loses_nothing` in `bindings/server/tests/rooms.rs`; `tools/mutants/back.py` |
| 1, 2, 4, 5 | `cargo xtask sync-test`: a page whose connection is cut while it and another write; the server stopped and started again under two open pages that go on writing |

## Not built yet

Work kept over a reload of the page while away (it lives in the page's memory), a transaction the
server refuses as too old told to the user, the others shown that someone is away, a limit on how
long or how much a page may write while away, what was dropped on starting again offered back to
the user (`Replica::reset` returns it; the shell does not show it).
