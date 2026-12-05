import { mount } from 'svelte';
import Page from './routes/+page.svelte';
import './app.css';

mount(Page, {
  target: document.getElementById('app'),
});
