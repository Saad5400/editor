<?php

namespace App\Services\Editor;

use Illuminate\Support\ServiceProvider;

/**
 * Binds the pass signer and the server client from `config/editor.php`. Register it in
 * `bootstrap/providers.php`. Not run by the editor's own checks: only the two classes it binds are.
 */
final class EditorServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->app->singleton(EditorPass::class, fn (): EditorPass => new EditorPass((string) config('editor.secret')));

        $this->app->singleton(EditorServer::class, fn ($app): EditorServer => new EditorServer(
            (string) config('editor.application_address'),
            $app->make(EditorPass::class),
        ));
    }
}
