<script setup lang="ts">
// The editor in a Vue page: a thin wrapper over the `<ed-editor>` element of the editor's shell.
// Serve the editor's `shell/` directory (with `shell/pkg`, its build) as static files and point
// `shell` at it. Not run by the editor's own checks: the element it wraps is.
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';

const props = withDefaults(
    defineProps<{
        // The address the shell's files are served under, without a trailing slash.
        shell: string;
        // Where browsers reach the rooms: `wss://…`. Leave out for a document of the page alone.
        server?: string;
        // The document's name on the server: letters, digits, - and _.
        doc?: string;
        // An address of the application that answers a fresh pass as text.
        passUrl?: string;
        // `auto`: on a telephone the document is shown to be read, not as it is printed.
        reading?: 'auto' | boolean;
        // The name this user's suggestions and comments are made under.
        who?: string;
        fonts?: { family: string; url: string; bold?: boolean; italic?: boolean }[];
        // Keeps a picture the user pasted or dropped and resolves with its address.
        upload?: (file: File) => Promise<string>;
        // The name shown over another user's caret, from who the pass says they are.
        names?: (who: string) => string;
        // The words on the menu a finger gets beside what it picked.
        words?: { copy?: string; cut?: string; paste?: string; all?: string };
        // The application's own box for a link's address: given the one there is, answers the new
        // one, '' for none, null for never mind.
        askLink?: (now: string) => string | null | Promise<string | null>;
    }>(),
    { fonts: () => [], reading: 'auto' },
);

const emit = defineEmits<{
    ready: [editor: { view: any; link: any; seat: string | null }];
    change: [change: any];
    field: [field: any];
    people: [people: { name: string; color: string }[]];
    state: [state: { state: 'live' | 'away' | 'refused'; reason?: string }];
    // The application gave the user another seat while they were in the room.
    seat: [seat: string];
    failed: [reason: string];
}>();

const host = ref<HTMLElement | null>(null);
const view = shallowRef<any>(null);
let element: any = null;

// What a parent calls through a template ref: `editor.value.run('toggle-bold')`.
defineExpose({
    view,
    run: (name: string, args: Record<string, unknown> = {}) => view.value?.run(name, args),
    ask: (name: string, args: Record<string, unknown> = {}) => view.value?.ask(name, args) ?? [],
});

onMounted(async () => {
    await import(/* @vite-ignore */ `${props.shell}/element.js`);
    element = document.createElement('ed-editor');
    const said: Record<string, string | undefined> = {
        server: props.server,
        doc: props.doc,
        'pass-url': props.passUrl,
        who: props.who,
        reading: props.reading === 'auto' ? 'auto' : props.reading ? 'true' : undefined,
        fonts: JSON.stringify(props.fonts),
    };
    for (const [name, value] of Object.entries(said)) {
        if (value) {
            element.setAttribute(name, value);
        }
    }
    element.upload = props.upload ?? null;
    element.names = props.names ?? null;
    element.words = props.words ?? null;
    element.askLink = props.askLink ?? null;
    element.style.height = '100%';
    element.addEventListener('ready', (event: CustomEvent) => {
        view.value = event.detail.view;
        emit('ready', event.detail);
    });
    element.addEventListener('change', (event: CustomEvent) => emit('change', event.detail));
    element.addEventListener('field', (event: CustomEvent) => emit('field', event.detail));
    element.addEventListener('people', (event: CustomEvent) => emit('people', event.detail));
    element.addEventListener('state', (event: CustomEvent) => emit('state', event.detail));
    element.addEventListener('seat', (event: CustomEvent) => emit('seat', event.detail.seat));
    element.addEventListener('failed', (event: CustomEvent) => emit('failed', event.detail.reason));
    host.value?.append(element);
});

onBeforeUnmount(() => {
    element?.remove();
    view.value = null;
});
</script>

<template>
    <div
        ref="host"
        class="h-full"
    />
</template>
