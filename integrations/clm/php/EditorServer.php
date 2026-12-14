<?php

namespace App\Services\Editor;

/**
 * The application's own side of the editor's server: questions, commands and files over HTTP
 * (docs/collaboration.md, section 4, in the editor's repository). Every call is made in a seat, with a
 * pass signed for it here.
 */
final class EditorServer
{
    public function __construct(
        private readonly string $address,
        private readonly EditorPass $pass,
        private readonly string $who = 'backend',
        private readonly int $timeoutSeconds = 30,
    ) {}

    /** What a plugin says about a document: `fields`, `blocks`, `clauses`, `suggestions`, `comments`, `images`, `cells`. */
    public function ask(string $document, string $question, array $args = [], string $seat = 'reader'): array
    {
        $said = $this->json('POST', "/v1/docs/{$document}/ask", $seat, $document, [
            'question' => $question,
            'args' => (object) $args,
        ]);

        return $said['records'] ?? [];
    }

    /** One command in a seat; true if it changed the document. Refused commands throw. */
    public function run(string $document, string $command, array $args = [], string $seat = 'owner'): bool
    {
        $said = $this->json('POST', "/v1/docs/{$document}/run", $seat, $document, [
            'command' => $command,
            'args' => (object) $args,
        ]);

        return (bool) ($said['changed'] ?? false);
    }

    /** The fields the document still waits for before it can be signed. */
    public function waitingFields(string $document): array
    {
        return $this->ask($document, 'fields', ['waiting' => true]);
    }

    /** Fill a field in the name of the party it belongs to: nothing else can be touched from that seat. */
    public function fillAsParty(string $document, string $party, string $field, string $value): bool
    {
        return $this->run($document, 'set-field', ['id' => $field, 'value' => $value], EditorPass::party($party));
    }

    /** Once a party has signed: what its fields were filled with stands, and it can change none of it. */
    public function settleParty(string $document, string $party): bool
    {
        return $this->run($document, 'settle-fields', ['party' => $party]);
    }

    /**
     * The document as a PDF file. `$pictures` are the files the application keeps for it, by the
     * address the document names each with; `$clean` leaves out the colours of fields and the
     * clauses that were left: the file to sign and keep. `$title` and `$author` are what a reader of the file shows it is called and who
     * wrote it; without a title the PDF is called what its first title says. `$backdrop` and `$cover`
     * are addresses among `$pictures`: one set behind every page — a letterhead — and one that is a
     * page of its own before the first. `$values` fills fields for this file alone, each by its id
     * — the document is not changed —, and `$appendix` are addresses among `$pictures`, each a page
     * of its own after the last: who signed and how that is checked.
     *
     * @param  array<string, string>  $values
     * @param  list<string>  $appendix
     */
    public function pdf(string $document, array $pictures = [], bool $clean = false, ?int $version = null, ?string $title = null, ?string $author = null, ?string $backdrop = null, ?string $cover = null, array $values = [], array $appendix = []): string
    {
        return $this->file('pdf', $document, $pictures, $clean, $version, $title, $author, ['backdrop' => $backdrop, 'cover' => $cover], $values, $appendix);
    }

    /**
     * The document as HTML, for a reader: its looks, titles, lists and tables, with no page around
     * it — put it into the application's own, an e-mail's say. `$clean` leaves out the clauses that
     * were left.
     */
    public function html(string $document, bool $clean = false, ?int $version = null): string
    {
        return $this->file('html', $document, [], $clean, $version, null, null);
    }

    /** The document as words alone, a block a line: for a search, a summary, a reader of text. */
    public function text(string $document, bool $clean = false, ?int $version = null): string
    {
        return $this->file('text', $document, [], $clean, $version, null, null);
    }

    /** The document as a Word file; asked for as the PDF is. */
    public function word(string $document, array $pictures = [], bool $clean = false, ?int $version = null, ?string $title = null, ?string $author = null): string
    {
        return $this->file('docx', $document, $pictures, $clean, $version, $title, $author);
    }

    /**
     * Give the people of a document another seat, at once: everyone the application names `$who`,
     * or with nobody named everyone who ever sat in it — after signing, `reseat($document, 'reader')`.
     * Answers how many were given it.
     */
    public function reseat(string $document, string $seat, ?string $who = null): int
    {
        $said = array_filter(['seat' => $seat, 'who' => $who], fn (?string $word) => $word !== null);

        return (int) ($this->json('POST', "/v1/docs/{$document}/seats", 'owner', $document, $said)['moved'] ?? 0);
    }

    /** A new document made out of another: a contract out of a template. */
    public function copy(string $from, string $to): void
    {
        $this->json('PUT', "/v1/docs/{$to}", 'owner', $to, ['copy_of' => $from]);
    }

    /**
     * A new document made from what the old editor stored — its JSON, as the Word and PDF
     * importers write it. Answers what of it had no place in the document, each kind with how often.
     *
     * @param  array<string, mixed>|string  $old
     * @return array<string, int>
     */
    public function import(string $document, array|string $old): array
    {
        return $this->json('PUT', "/v1/docs/{$document}", 'owner', $document, ['import' => $old])['left_out'] ?? [];
    }

    /** A new document made from one as a page's editor wrote it out (`view.snapshot()`), its bytes. */
    public function put(string $document, string $snapshot): void
    {
        $this->json('PUT', "/v1/docs/{$document}", 'owner', $document, ['snapshot' => base64_encode($snapshot)]);
    }

    /** A document as it stands, written out as a page's editor opens it: its bytes. */
    public function snapshot(string $document): string
    {
        $written = $this->json('GET', "/v1/docs/{$document}/snapshot", 'reader', $document)['snapshot'] ?? '';

        return (string) base64_decode((string) $written, true);
    }

    /**
     * Where the document's fields stand on the pages of the file made of it: `pages` (each page's
     * `width` and `height`) and `fields` (`id`, `page` counted from nought, `x`, `y`, `width`,
     * `height`), in points — what the application places a signature's box or a form's by.
     *
     * @return array{pages: list<array{width: float, height: float}>, fields: list<array<string, mixed>>}
     */
    public function places(string $document): array
    {
        return $this->json('GET', "/v1/docs/{$document}/places", 'reader', $document);
    }

    /**
     * A document as it stands, in the JSON the editor used before stored documents as: for what
     * of the application still reads contracts so (their fields, clauses, blocks and tables).
     */
    public function old(string $document): array
    {
        return $this->json('GET', "/v1/docs/{$document}/old", 'reader', $document);
    }

    /**
     * What a snapshot the application keeps itself reads as — HTML and words alone — without a
     * document being kept for it: a short text the application stores in its own tables.
     *
     * @return array{html: string, text: string}
     */
    public function read(string $snapshot): array
    {
        $document = 'tmp-'.bin2hex(random_bytes(12));
        $this->put($document, $snapshot);

        try {
            return ['html' => $this->html($document), 'text' => $this->text($document)];
        } finally {
            $this->remove($document);
        }
    }

    /** Take a document away; false if there was none. */
    public function remove(string $document): bool
    {
        return (bool) ($this->json('DELETE', "/v1/docs/{$document}", 'owner', $document)['removed'] ?? false);
    }

    /**
     * How a document stands: whether it is stored, the number of its last change, who is in it,
     * and everyone who ever wrote in it (`writers`: the number their writing carries, as a
     * difference between versions tells it, and who the pass said they are).
     */
    public function about(string $document): array
    {
        return $this->json('GET', "/v1/docs/{$document}", 'reader', $document);
    }

    /** The saved versions of a document, oldest first. */
    public function versions(string $document): array
    {
        return $this->json('GET', "/v1/docs/{$document}/versions", 'reader', $document)['versions'] ?? [];
    }

    /** Save the document as it stands under a name; null if it reads as its last version does. */
    public function saveVersion(string $document, ?string $name = null): ?array
    {
        $body = $name === null ? (object) [] : ['name' => $name];

        return $this->json('POST', "/v1/docs/{$document}/versions", 'owner', $document, $body)['saved'] ?? null;
    }

    /** Make the document read as a saved version did. */
    public function restore(string $document, int $version): void
    {
        $this->json('POST', "/v1/docs/{$document}/restore", 'owner', $document, ['seq' => $version]);
    }

    private function file(string $kind, string $document, array $pictures, bool $clean, ?int $version, ?string $title, ?string $author, array $more = [], array $values = [], array $appendix = []): string
    {
        $path = "/v1/docs/{$document}/{$kind}".($version === null ? '' : "?version={$version}");
        $about = array_filter(['title' => $title, 'author' => $author] + $more, fn (?string $said) => $said !== null && $said !== '');
        if ($values !== []) {
            $about['values'] = (object) $values;
        }
        if ($appendix !== []) {
            $about['appendix'] = array_values($appendix);
        }
        $sent = $pictures === [] && ! $clean && $about === []
            ? null
            : ['pictures' => (object) array_map('base64_encode', $pictures), 'clean' => $clean] + $about;

        return $this->send($sent === null ? 'GET' : 'POST', $path, 'reader', $document, $sent);
    }

    private function json(string $method, string $path, string $seat, string $document, array|object|null $body = null): array
    {
        $said = json_decode($this->send($method, $path, $seat, $document, $body), true);

        return is_array($said) ? $said : [];
    }

    private function send(string $method, string $path, string $seat, string $document, array|object|null $body): string
    {
        $headers = ['Authorization: Bearer '.$this->pass->for($document, $this->who, $seat, 60)];
        $request = curl_init(rtrim($this->address, '/').$path);
        curl_setopt_array($request, [
            CURLOPT_CUSTOMREQUEST => $method,
            CURLOPT_RETURNTRANSFER => true,
            CURLOPT_TIMEOUT => $this->timeoutSeconds,
        ]);

        if ($body !== null) {
            $headers[] = 'Content-Type: application/json';
            curl_setopt($request, CURLOPT_POSTFIELDS, json_encode($body, JSON_UNESCAPED_UNICODE));
        }

        curl_setopt($request, CURLOPT_HTTPHEADER, $headers);
        $answer = curl_exec($request);
        $status = curl_getinfo($request, CURLINFO_RESPONSE_CODE);
        $failure = curl_error($request);
        curl_close($request);

        if ($answer === false) {
            throw new EditorServerException("The editor's server cannot be reached: {$failure}", 0);
        }

        if ($status >= 400) {
            $reason = json_decode($answer, true)['error'] ?? $answer;

            throw new EditorServerException(is_string($reason) ? $reason : 'refused', $status);
        }

        return $answer;
    }
}
