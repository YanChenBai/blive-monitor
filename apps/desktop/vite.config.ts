/// <reference types="veldorajs/node" />

import { defineConfig } from '@byc/vp-config';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';

export default defineConfig({
  veldora: {
    main: {
      build: {
        externalizeDeps: { exclude: ['@blive-monitor/rpc'] },
      },
    },
    preload: {
      build: {
        externalizeDeps: false,
        rolldownOptions: { output: { format: 'cjs', entryFileNames: 'index.cjs' } },
      },
    },
    renderer: {
      plugins: [vue(), tailwindcss()],
    },
  },
});
