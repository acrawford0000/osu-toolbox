<script lang="ts">
  import { Input } from './ui/input';
  let {
    label,
    min = 0,
    max,
    step = 'any',
    value,
    change,
  }: {
    label: string;
    min?: number;
    max?: number;
    step?: string;
    value: number | null;
    change: (next: number | null) => void;
  } = $props();
  const id = $props.id();
</script>

<div class="grid min-w-0 gap-2">
  <label class="font-medium text-sm" for={id}>{label}</label>
  <Input
    {id}
    type="number"
    {min}
    {max}
    {step}
    {value}
    placeholder="Any"
    onchange={(e) => {
      const el = e.currentTarget;
      if (!el.checkValidity()) {
        el.reportValidity();
        el.value = value?.toString() ?? '';
        return;
      }
      change(el.value === '' ? null : el.valueAsNumber);
    }}
  />
</div>
