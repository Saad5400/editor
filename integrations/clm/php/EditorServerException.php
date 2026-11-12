<?php

namespace App\Services\Editor;

/** What the editor's server refused, with its HTTP status: 401 the door, 404 nothing there, 422 refused. */
final class EditorServerException extends \RuntimeException {}
