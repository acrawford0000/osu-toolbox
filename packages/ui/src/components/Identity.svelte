<script lang="ts">
  let {
    name,
    description,
    avatar,
    cover,
  }: { name: string; description: string; avatar?: string | null; cover?: string | null } =
    $props();
  let failedAvatar = $state<string>();
  let failedCover = $state<string>();
</script>

<div class="relative">
  <div class="h-20 bg-gradient-to-br from-accent via-secondary to-sidebar">
    {#if cover && cover !== failedCover}
      <img
        src={cover}
        alt=""
        class="size-full object-cover"
        referrerpolicy="no-referrer"
        loading="lazy"
        onerror={() => {
          failedCover = cover ?? undefined;
        }}
      />
    {/if}
  </div>
  <div class="px-4 -mt-7 flex flex-col gap-1.5 items-start">
    <div
      class="size-14 rounded-full overflow-hidden border-4 border-card bg-secondary text-lg font-semibold text-primary grid place-items-center"
    >
      {#if avatar && avatar !== failedAvatar}
        <img
          src={avatar}
          alt=""
          class="size-full object-cover"
          referrerpolicy="no-referrer"
          loading="lazy"
          onerror={() => {
            failedAvatar = avatar ?? undefined;
          }}
        />
      {:else}{Array.from(name.trim())[0]?.toUpperCase() ?? '?'}{/if}
    </div>
    <div class="min-w-0 max-w-full">
      <h3 class="font-semibold text-lg wrap-anywhere tracking-tight">{name}</h3>
      <p class="text-sm text-muted-foreground wrap-anywhere">{description}</p>
    </div>
  </div>
</div>
