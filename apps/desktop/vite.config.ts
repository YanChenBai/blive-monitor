/// <reference types="veldorajs/node" />

import { defineConfig } from '@byc/vp-config';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';

export default defineConfig({
  veldora: {
    main: {},
    renderer: {
      plugins: [vue(), tailwindcss()],
    },
  },
});
