<?php

// config/editor.php

return [
    // Where browsers reach the rooms (WebSocket), behind the proxy that brings TLS.
    'rooms_address' => env('EDITOR_ROOMS_ADDRESS', 'ws://127.0.0.1:8090'),

    // Where this application asks and writes over HTTP. Only the application's machines reach it.
    'application_address' => env('EDITOR_APPLICATION_ADDRESS', 'http://127.0.0.1:8091'),

    // The secret the server was started with: at least 32 bytes, shared with nobody else.
    'secret' => env('EDITOR_SECRET', ''),

    // The fonts pages are set in. The same files must be in the server's fonts directory.
    'fonts' => [
        ['family' => 'amiri', 'url' => '/fonts/Amiri-Regular.ttf'],
        ['family' => 'amiri', 'url' => '/fonts/Amiri-Bold.ttf', 'bold' => true],
    ],
];
