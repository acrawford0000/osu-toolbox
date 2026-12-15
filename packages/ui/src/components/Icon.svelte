<script lang="ts" module>
  import {
    ArrowRight,
    FolderOpen,
    ChartNoAxesCombined,
    Blocks,
    ChevronDown,
    Check,
    CircleAlert,
    CircleCheck,
    CircleDashed,
    Columns3,
    Eye,
    Info,
    Layers,
    LoaderCircle,
    Monitor,
    Moon,
    MousePointer2,
    Palette,
    Redo2,
    Search,
    Settings2,
    Sun,
    Table2,
    TextCursorInput,
    Trash2,
    X,
  } from '@lucide/svelte';
  const icons = {
    ArrowRight,
    FolderOpen,
    ChartNoAxesCombined,
    Blocks,
    ChevronDown,
    Check,
    CircleAlert,
    CircleCheck,
    CircleDashed,
    Columns3,
    Eye,
    Info,
    Layers,
    LoaderCircle,
    Monitor,
    Moon,
    MousePointer2,
    Palette,
    Redo2,
    Search,
    Settings2,
    Sun,
    Table2,
    TextCursorInput,
    Trash2,
    X,
  };
  export type IconName = keyof typeof icons;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: IconName; size?: 14 | 16 | 18 | 20 | 24 | 32 } = $props();
  let Glyph = $derived(icons[name]);
</script>

<Glyph {size} strokeWidth={1.8} aria-hidden="true" />
