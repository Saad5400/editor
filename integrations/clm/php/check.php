<?php

// Try the pass signer and the server client against a running editor server:
//   php check.php <application's address> <secret file>
// With the three classes loaded (by the application's autoloader, or required before this file).

namespace App\Services\Editor;

[$address, $secretFile] = [$argv[1] ?? '', $argv[2] ?? ''];
$secret = $secretFile === '-' ? (string) getenv('EDITOR_SECRET') : trim((string) file_get_contents($secretFile));
$server = new EditorServer($address, new EditorPass($secret));
$doc = 'check-'.bin2hex(random_bytes(4));
$passed = 0;
$check = function (string $what, bool $ok, mixed $got = null) use (&$passed): void {
    if (! $ok) {
        fwrite(STDERR, "FAILED: {$what}: ".json_encode($got, JSON_UNESCAPED_UNICODE)."\n");
        exit(1);
    }
    $passed++;
};

$blocks = $server->ask($doc, 'blocks');
$check('a new document has one empty block', count($blocks) === 1 && $blocks[0]['text'] === '', $blocks);
$check('a block is added from this side', $server->run($doc, 'add-block', ['text' => 'من جهة التطبيق', 'ref' => 'opening']));
$read = $server->ask($doc, 'blocks', ['ref' => 'opening']);
$check('and read back by its name', ($read[0]['text'] ?? null) === 'من جهة التطبيق', $read);
$check('nothing waits to be filled', $server->waitingFields($doc) === []);
$noted = $server->run($doc, 'add-comment', ['ref' => 'opening', 'quote' => 'جهة', 'text' => 'لماذا؟', 'who' => 'backend']);
$notes = $server->ask($doc, 'comments');
$check('a note is written about words of a named block, with no caret', $noted && count($notes) === 1 && $notes[0]['about'] === 'جهة', $notes);
$check('words that are not there make no note', ! $server->run($doc, 'add-comment', ['ref' => 'opening', 'quote' => 'nowhere', 'text' => 'x', 'who' => 'backend']));
try {
    $server->run($doc, 'add-block', ['text' => 'no'], 'reader');
    $check('a reader writes nothing', false);
} catch (EditorServerException $refused) {
    $check('a reader writes nothing', $refused->getCode() === 422, $refused->getCode());
}
try {
    (new EditorServer($address, new EditorPass(str_repeat('x', 32))))->ask($doc, 'blocks');
    $check('another secret opens nothing', false);
} catch (EditorServerException $refused) {
    $check('another secret opens nothing', $refused->getCode() === 401, $refused->getCode());
}
$about = $server->about($doc);
$check('the document says how it stands', ($about['stored'] ?? false) === true && $about['seq'] >= 1, $about);
$saved = $server->saveVersion($doc, 'first');
$check('a version is saved and listed', ($saved['name'] ?? null) === 'first' && count($server->versions($doc)) === 1, $saved);
$server->run($doc, 'add-block', ['after' => 'opening', 'text' => 'later']);
$server->restore($doc, $saved['seq']);
$check('and the document goes back to it', count($server->ask($doc, 'blocks')) === 2, $server->ask($doc, 'blocks'));
$copy = $doc.'-copy';
$server->copy($doc, $copy);
$check('a document is made out of another', ($server->ask($copy, 'blocks', ['ref' => 'opening'])[0]['text'] ?? '') === 'من جهة التطبيق');
$written = $server->snapshot($copy);
$fromIt = $doc.'-put';
$server->put($fromIt, $written);
$read = $server->read($written);
$check('a document is written out, made again of that, and read without being kept', strlen($written) > 20 && ($server->ask($fromIt, 'blocks', ['ref' => 'opening'])[0]['text'] ?? '') === 'من جهة التطبيق' && $server->remove($fromIt) === true && str_contains($read['html'], 'من جهة التطبيق') && str_contains($read['text'], 'من جهة التطبيق'), $read);
$places = $server->places($copy);
$check('the pages of its file and where its fields stand on them are told', count($places['pages'] ?? []) >= 1 && is_array($places['fields'] ?? null), $places);
$old = ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'من المحرر القديم']]], ['type' => 'mystery']]];
$brought = $doc.'-old';
$leftOut = $server->import($brought, $old);
$check('a document is made from what the old editor stored', ($server->ask($brought, 'blocks')[0]['text'] ?? '') === 'من المحرر القديم' && array_sum($leftOut) === 1 && $server->remove($brought) === true, $leftOut);
$server->import($brought, $old);
$oldBack = $server->old($brought);
$check('a document is written out as the old editor stored it', ($oldBack['type'] ?? '') === 'doc' && ($oldBack['content'][0]['type'] ?? '') === 'paragraph' && ($oldBack['content'][0]['content'][0]['text'] ?? '') === 'من المحرر القديم' && is_string($oldBack['content'][0]['attrs']['id'] ?? null) && $server->remove($brought) === true, $oldBack);
try {
    $server->pdf($doc, [], false, null, null, null, null, null, ['nobody' => 'x']);
    $check('a value for a field there is none of is refused', false);
} catch (EditorServerException $refused) {
    $check('a value for a field there is none of is refused', $refused->getCode() === 422, $refused->getCode());
}
$word = $server->word($doc);
$check('the document is handed over as a Word file', str_starts_with($word, 'PK'), substr($word, 0, 8));
try {
    $pdf = $server->pdf($doc, clean: true);
    $check('and as a PDF file', str_starts_with($pdf, '%PDF-'), substr($pdf, 0, 8));
} catch (EditorServerException $none) {
    $check('a server without fonts says it makes no files', $none->getCode() === 404, $none->getCode());
}
$words = $server->text($doc);
$check('as words alone', is_string($words) && ! str_contains($words, '<'), substr($words, 0, 40));
$html = $server->html($doc);
$check('and as HTML for a reader', str_contains($html, '<p') && ! str_contains($html, 'data-ed-'), substr($html, 0, 60));
$named = $server->word($doc, title: 'عقد', author: 'Qanoniah');
$check('a file is told what it is called and who wrote it', str_contains($named, 'docProps/core.xml') && ! str_contains($word, 'docProps/core.xml'));
$check('the outline of titles is told', $server->ask($doc, 'titles') === []);
$check('everyone is given a seat at once', $server->reseat($doc, 'reader') === 0, 'nobody sat in it');
try {
    $server->reseat($doc, 'king');
    $check('a seat nobody knows is given to nobody', false);
} catch (EditorServerException $refused) {
    $check('a seat nobody knows is given to nobody', $refused->getCode() === 422, $refused->getCode());
}
$check('the copy is taken away', $server->remove($copy) === true && $server->remove($copy) === false);
$server->remove($doc);
echo "editor check: {$passed} checks passed against {$address}\n";
