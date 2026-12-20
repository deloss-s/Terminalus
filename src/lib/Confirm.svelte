<script lang="ts">
  // A delete button that asks once more in place.
  let { label, confirm, onconfirm }: { label: string; confirm: string; onconfirm: () => void } = $props();
  let asking = $state(false);
</script>

{#if asking}
  <div class="stack">
    <p class="muted">{confirm}</p>
    <div class="row">
      <button type="button" class="btn danger" onclick={onconfirm}>{label}</button>
      <button type="button" class="btn" onclick={() => (asking = false)}>Cancel</button>
    </div>
  </div>
{:else}
  <button type="button" class="btn danger" onclick={() => (asking = true)}>{label}</button>
{/if}
