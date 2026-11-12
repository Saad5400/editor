<?php

namespace App\Http\Controllers;

use App\Services\Editor\EditorPass;
use Illuminate\Http\Request;
use Illuminate\Http\Response;

/**
 * Hands the page a fresh pass for a contract's document: `GET /editor-pass/{contract}`. The page
 * asks again whenever its connection comes back, so passes can be short-lived.
 *
 * A sketch: the two lines marked are the application's own rules and are not written here. Not run
 * by the editor's own checks.
 */
final class EditorPassController extends Controller
{
    public function __invoke(Request $request, string $contract, EditorPass $pass): Response
    {
        // The application's own rule: may this user open this contract at all?
        $this->authorize('view', [/* the contract model */]);

        // The application's own rule: which seat — owner, editor, suggester, reader, party:<name>.
        $seat = 'reader';

        $document = 'contract-'.$contract;

        return response($pass->for($document, (string) $request->user()->getKey(), $seat), 200)
            ->header('Content-Type', 'text/plain')
            ->header('Cache-Control', 'no-store');
    }
}
