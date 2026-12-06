import {mount} from 'svelte';
import Overlay from './Overlay.svelte';
import './styles/overlay.css';

mount(Overlay, {target: document.getElementById('app')!});
