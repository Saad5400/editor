# 0082 — Live editing without a server: a lease the application grants, peers, and the save as a filter

Status: accepted, 2026-12-15. Source: an application should not have to run the editor's server
(ADR 0075 moved everything else into `editor-cli`), and writing together must never be locked to
one writer at a time. Supersedes, for an application that runs no server, ADRs 0013, 0023 and
0069; ADR 0024's coming back carries over with the host in the server's place.

## Decisions

1. **The application grants a lease with a term.** One page at a time sequences (ADR 0001's
   sequencer, unchanged, in the page as `Host`); the application grants it the lease, numbered by a
   term that only ever rises, and the page renews it while it holds it. The lease decides who
   orders edits, never who may write: any writer's page can take a lease that is free or lapsed.
2. **The save is a filter.** Only the host saves: the transactions of the commits after the saved
   one, in order. The application replays them with `editor-cli save` over its saved document, with
   the seats *it* knows, through the same `Host`. A transaction whose writer may not write keeps its
   place and changes nothing; the rest are kept. What the application stores is its replay, never
   the page's bytes.
3. **A repair actor per term**, `REPAIR_BIT | term` (`ed_sync::repair_actor`): two terms never make
   the same id. Its counter is **kept by the application** and handed back at the next save and
   resume (`repair_next`), since a snapshot does not show every id a repair took.
4. **Every write that is not the host's save starts a new term**: a save the replay did not make
   the same as the host said (`same: false`), a save by a writer away from any host (`rebase`), a
   whole document written by the application, and a change of who may write. The host's next save
   or renewal is refused; it, or another, takes the next term from the saved document.
5. **A key per term for writers.** The application gives the term's key to writers only, over its
   own authenticated requests. Every frame between pages and every commit carries a MAC of it, so a
   reader, or a writer whose term is over, cannot write as a writer through any page.
6. **Peers talk directly where they can.** Frames go over a WebRTC data channel to the host; where
   none opens, over the application's channel (Laravel Echo's whispers, at most 8 KB each, chunked).
   The application's channel also introduces the pages to each other.
7. **The application's word is the only "saved".** A page drops what it kept of its own only when
   the application says a save took it (`acked`), by its event or by asking.
8. **A key per page.** Each page makes an ECDSA P-256 key that never leaves it and gives the
   application its public half at `join`; the application keeps it as that actor's and hands it to
   any page that asks (`keys`). The page signs every frame, every offer and answer of the direct
   path (which name its DTLS fingerprint), and every transaction its writer makes. A page takes a
   frame or an offer only when it is signed by the page it names, a host orders a transaction only
   when its own writer signed it, and the application replays a save only when every transaction in
   it is signed by its writer's page, and a writer's lone save only with that writer's own. So no
   page, the host included, speaks, opens a path, or writes as another.
9. **The host's log starts at the save.** When the application says it saved commit `n`, the host
   drops the commits up to `n`: a page behind them starts again from the saved document and takes
   what came after from the host.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 2 | `a_save_keeps_what_writers_did_drops_what_others_did_and_takes_nothing_twice` (`bindings/cli/tests/standard.rs`), `save_keeps_what_an_editor_wrote_and_drops_what_a_reader_wrote` (`bindings/cli/tests/clm.rs`), `the_application_replaying_what_a_host_made_gets_its_state_and_drops_only_who_may_not_write` |
| 3 | `two_terms_repair_with_ids_of_their_own`, `a_resumed_host_takes_up_the_repair_counter_the_application_kept` (`crates/sync/tests/host.rs`) |
| 1, 5 | `a_page_holding_the_lease_orders_writers_and_refuses_who_the_application_said_may_not` (`bindings/wasm/tests/host.rs`); the page's side is `shell/peers.js`, taken by `mount` as `options.peers` |
| 8 | `cargo xtask peers-test` (`tools/web/peers.mjs`): no page writes, speaks as the host, or opens or closes a path as another |
| 9 | `what_was_saved_is_not_taken_again_and_a_save_drops_what_it_kept` (`crates/sync/tests/host.rs`) |

The application keeps the term, the lease, the saved sequence number, `acked` and `repair_next`
with its document, and checks them in the same transaction as it writes the document: a save of a
term that is over is refused before anything is replayed.

## Not built yet

Commits held only by a page that left, when neither the writer nor the next host has them, are lost
with it; their writer's page sends them again until the application says they were saved. The host
is trusted with the order and with what it shows live: the repairs in its commits are its own, and
only the application's replay of the signed transactions is saved.
