<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';

  onMount(() => {
    void goto('/launcher', { replaceState: true });
  });
</script>

<div style="min-height:100vh;padding:16px;background:var(--bg-solid,#141415);color:var(--fg,#ededed);">
  正在打开 miniBot…
</div>
