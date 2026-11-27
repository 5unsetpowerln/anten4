// The viewer of an offline copy: reads the articles saved in the page and shows them as the app does.
import { mount } from 'svelte';
import '../app.css';
import { DATA_ID, type OfflineCopy } from '#lib/offline.ts';
import Viewer from './Viewer.svelte';

const copy: OfflineCopy = JSON.parse(document.getElementById(DATA_ID)!.textContent!);
mount(Viewer, { target: document.getElementById('app')!, props: { copy } });
