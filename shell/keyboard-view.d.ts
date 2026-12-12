import type { Request } from './wire.js';

export interface KeyboardView {
    request(): Request;
    paged(direction: 1 | -1, extend: boolean, request: Request): Request | null;
    without: readonly string[];
    floatClicked(): boolean;
    eraseField(request: Request): Request | null;
    fieldPicked(): unknown;
    leaving: boolean;
    look(): { props: { raise?: string } };
}
