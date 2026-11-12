<?php

namespace App\Services\Editor;

/**
 * Signs the passes the editor's server lets people in with (docs/adr/0023 in the editor's repository).
 * The secret is the one the server was started with; nobody else may read it.
 */
final class EditorPass
{
    public const SEATS = ['owner', 'editor', 'suggester', 'commenter', 'reader'];

    public function __construct(private readonly string $secret)
    {
        if (strlen($secret) < 32) {
            throw new \InvalidArgumentException('The editor secret must be at least 32 bytes.');
        }
    }

    /** A pass for one person in one document: good for a few minutes, the page asks again. */
    public function for(string $document, string $who, string $seat, int $goodForSeconds = 300): string
    {
        if (! preg_match('/^[A-Za-z0-9_-]{1,64}$/', $document) && $document !== '*') {
            throw new \InvalidArgumentException('A document is named with letters, digits, - and _.');
        }

        if (! in_array($seat, self::SEATS, true) && ! preg_match('/^party:[^\r\n]+$/', $seat)) {
            throw new \InvalidArgumentException("There is no seat called {$seat}.");
        }

        if ($who === '' || preg_match('/[\r\n]/', $who)) {
            throw new \InvalidArgumentException('Who the pass is for is one line.');
        }

        $words = implode("\n", ['v1', $document, $who, $seat, time() + $goodForSeconds]);

        return rtrim(strtr(base64_encode($words), '+/', '-_'), '=').'.'.hash_hmac('sha256', $words, $this->secret);
    }

    /** The seat of a party who signs: it fills the fields whose party it is and nothing else. */
    public static function party(string $name): string
    {
        return 'party:'.$name;
    }
}
