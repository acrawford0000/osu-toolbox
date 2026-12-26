<script lang="ts">
  import { Badge, Icon } from '@osu-toolbox/ui';
  import { labels, type Finding } from './desktop';

  let { status }: { status: Finding['kind'] | 'readable' } = $props();
  const appearance = {
    audio: { icon: 'FileMusic', variant: 'warning' },
    missing: { icon: 'CircleAlert', variant: 'warning' },
    matching: { icon: 'Copy', variant: 'info' },
    unchecked: { icon: 'CircleDashed', variant: 'secondary' },
    changed: { icon: 'RotateCcw', variant: 'warning' },
    readable: { icon: 'CircleCheck', variant: 'success' },
  } as const;
</script>

<Badge variant={appearance[status].variant}>
  <Icon name={appearance[status].icon} size={14} />
  {status === 'readable' ? 'Readable' : labels[status]}
</Badge>
