<script setup lang="ts">
import { useQuery } from '@pinia/colada';

import { rpc } from '../rpc';

const { data, error, refetch } = useQuery(rpc.app.getInfo.queryOptions());
</script>

<template>
  <main class="grid min-h-screen place-items-center bg-neutral-950 text-neutral-100">
    <h1 v-if="data" class="text-2xl font-medium">{{ data.name }}</h1>
    <div v-else-if="error" class="flex flex-col items-center gap-3">
      <p role="alert">无法连接桌面主进程</p>
      <button
        class="rounded border border-neutral-600 px-3 py-1.5 hover:bg-neutral-800"
        type="button"
        @click="refetch()"
      >
        重试
      </button>
    </div>
  </main>
</template>
