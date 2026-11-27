import { MediaQuery } from 'svelte/reactivity';

/**
 * The room in px that a panel docked at the edge of the window (the chat) takes. The layout leaves
 * it free, so the panel sits beside the page instead of over it.
 */
export const dock = $state({ right: 0, bottom: 0 });

/** Wide enough to dock beside a readable article; narrower screens such as phones dock at the bottom. */
export const dockAtRight = new MediaQuery('(min-width: 768px)');
