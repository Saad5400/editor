# The editor in CLM: what to copy, and where

Nothing in the CLM repository uses the editor yet. This directory holds the pieces that go into it,
ready to copy, and says which of them were tried and how. The general guides are
[`docs/getting-started.md`](../../docs/getting-started.md) and [`docs/collaboration.md`](../../docs/collaboration.md).

## What is here

| File | Goes to | Tried |
| --- | --- | --- |
| `php/EditorPass.php` | `app/Services/Editor/` | yes — `php/check.php`, run with CLM's own PHP against a running editor server |
| `php/EditorServer.php`, `php/EditorServerException.php` | `app/Services/Editor/` | yes — the same check: 24 checks (ask, run, a document written out and made again of that, a note about words of a named block, a refused seat, a wrong secret, versions, restore, copy, the old editor's JSON made into a document, a value for one file refused where no field has the name, remove, Word and PDF files, a file's title, the outline, seats given at once) |
| `php/EditorServiceProvider.php` | `app/Services/Editor/`, and a line in `bootstrap/providers.php` | syntax only |
| `php/config-editor.php` | `config/editor.php` | syntax only |
| `php/EditorPassController.php` | `app/Http/Controllers/` | syntax only; a sketch — who may open a contract, and in which seat, is CLM's rule to write |
| `vue/ContractEditor.vue` | `resources/js/components/` | compiled with CLM's Vue compiler; not run in a page. The `<ed-editor>` element it wraps is run by `cargo xtask web-test` |

The two classes that carry the logic use nothing of Laravel (plain `curl`), so they can be checked
outside the application.

## The steps

1. **Run the server** beside CLM (see `docs/collaboration.md`, section 1): a directory for the documents,
   a secret of at least 32 bytes, a directory with the fonts. In development:

   ```bash
   head -c 48 /dev/urandom | base64 > /srv/editor/secret
   ed-clm-server 0.0.0.0:8090 /srv/editor/documents /srv/editor/secret 127.0.0.1:8091 /srv/editor/fonts
   ```

   Browsers reach the first address through CLM's proxy (WebSocket, with TLS); only CLM's own
   machines may reach the second.

2. **Serve the shell**: build it (`cargo xtask web`) and publish the `shell/` directory — with
   `shell/pkg` — as static files, for example under `public/editor/`. No bundler is needed; the
   files are ES modules.

3. **Copy the PHP files**, register the provider, and set `EDITOR_ROOMS_ADDRESS`,
   `EDITOR_APPLICATION_ADDRESS` and `EDITOR_SECRET` (the content of the secret file).

4. **Give the page its passes**: a route to `EditorPassController`, with CLM's own check of who may
   open the contract and the seat they get — `owner`, `editor`, `suggester`, `commenter`, `reader`, or
   `party:<name>` for someone who only fills their own fields.

5. **Put the editor on the page**:

   ```vue
   <ContractEditor
       ref="editor"
       shell="/editor"
       :server="roomsAddress"
       :doc="`contract-${contract.id}`"
       :pass-url="route('editor.pass', contract.id)"
       :who="user.name"
       :fonts="fonts"
       :upload="uploadPicture"
       toolbar
       menus
       hint="اكتب، أو اضغط / لإدراج شيء"
       ruler
       spelling
       :ask-link="askForLink"
       @ready="({ seat }) => (canWrite = seat !== 'reader')"
       @field="openFieldDialog"
       @people="(people) => (present = people)"
   />
   ```

   Serve `shell/spell-pkg/` and `dictionaries/` beside the shell for `spelling`.
   `toolbar`, `menus` and `ruler` are the ready ones (`docs/customising.md`: their items, words and
   look are CLM's to change); finding and replacing (Ctrl+F, Ctrl+H) is there unless
   `:find="false"`. The editor's own words are Arabic unless `lang="en"`. A contract that is the pages of a PDF takes `profile="pages"`, a saved
   message or what a clause is for `profile="text"`. Or drive it from CLM's own toolbar: `editor.value.run('toggle-bold')`,
   `editor.value.ask('fields', { waiting: true })`. A clause is folded to its title for this
   user alone with `editor.value.fold(id)` — the old editor's rule for clauses not decided yet
   is three lines in `docs/forms.md`. Every command and question:
   [`docs/commands.md`](../../docs/commands.md).

6. **Move the stored contracts** once: `ed-clm-migrate <file> <documents>` with the old editor's
   JSON, one document a line (`docs/collaboration.md`). All 244 contracts of the development database
   come over with nothing left out; production has not been tried.

7. **From CLM's own side** — workflows, signing, exports — use `EditorServer`:

   ```php
   $server = app(EditorServer::class);

   $server->copy("template-{$template->id}", "contract-{$contract->id}");   // a contract from a template
   $waiting = $server->waitingFields("contract-{$contract->id}");           // what must be filled before signing
   $open = $server->ask("contract-{$contract->id}", 'suggestions');         // suggestions nobody answered
   $server->fillAsParty("contract-{$contract->id}", 'buyer', 'buyer-signature', $signatureUrl);
   $server->settleParty("contract-{$contract->id}", 'buyer');               // the buyer signed: its fields stand
   $pdf = $server->pdf("contract-{$contract->id}", pictures: [$signatureUrl => $bytes], clean: true,
       title: $contract->title, author: $workspace->name);
   $letter = $server->pdf("contract-{$contract->id}", pictures: ['/brand/paper.png' => $paper], backdrop: '/brand/paper.png');
   $mail = $server->html("contract-{$contract->id}", clean: true);          // for an e-mail: put it into CLM's own page
   $index = $server->text("contract-{$contract->id}");                      // for a search, a summary
   $outline = $server->ask("contract-{$contract->id}", 'titles');           // titles, for a list beside the pages
   $server->reseat("contract-{$contract->id}", 'reader');                   // signed: everyone reads, at once
   ```

## Trying the PHP side

Start an editor server, then, with the three classes loaded:

```bash
php check.php http://127.0.0.1:8091 /srv/editor/secret
```

It makes a document of its own, asks, writes, saves and restores a version, copies, asks for the
files, and takes what it made away again.

## What CLM still has to decide or write

- Who gets which seat, and when a contract becomes read-only (after signing: `reseat(…, 'reader')`
  for those in the room, and `reader` in the passes handed out from then on).
- Where pictures are kept (`upload`), and how their bytes reach `pdf()` when the file is made.
- The panels beside the pages: fields, comments, suggestions, versions, the outline of titles.
  The editor tells what they show (`ask`) and does what their buttons ask (`run`); drawing them
  is CLM's. So is the box that asks for a link's address (`askLink`), if the browser's own is
  not wanted.
- What replaces the old editor's Yjs documents and their server once the move is made.
