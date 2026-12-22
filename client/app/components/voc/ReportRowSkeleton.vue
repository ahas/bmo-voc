<template>
  <!-- The shape a report's row holds while its page is read. -->
  <div class="flex min-h-14 items-center gap-3 border-b border-default py-2 ps-3 pe-4">
    <SkeletonBar class="size-5 rounded-full" />
    <SkeletonBar class="size-5 rounded-full" />
    <div class="flex min-w-0 flex-1 flex-col">
      <SkeletonLine size="base" width="w-48" />
      <SkeletonLine width="w-32" />
    </div>
  </div>
</template>

<script setup lang="ts">
import SkeletonBar from "bmo-ui/app/components/SkeletonBar.vue";
import SkeletonLine from "bmo-ui/app/components/SkeletonLine.vue";
</script>
