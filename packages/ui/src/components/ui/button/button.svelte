<script lang="ts" module>
  import { type VariantProps, tv } from 'tailwind-variants';
  import { cn, type WithElementRef } from '../../../utils.js';
  import type { HTMLAnchorAttributes, HTMLButtonAttributes } from 'svelte/elements';

  export const buttonVariants = tv({
    base: 'inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-lg border border-transparent text-sm font-medium transition-colors disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0',
    variants: {
      variant: {
        default:
          'bg-primary text-primary-foreground hover:shadow-sm hover:ring-2 hover:ring-ring/40',
        outline: 'border-input bg-transparent hover:bg-muted',
        secondary:
          'bg-secondary text-secondary-foreground hover:shadow-sm hover:ring-2 hover:ring-ring/40',
        ghost: 'hover:bg-muted hover:text-foreground',
        inline:
          'h-auto flex-1 min-w-36 justify-start whitespace-normal text-left wrap-anywhere hover:bg-accent aria-pressed:bg-accent aria-pressed:text-accent-foreground',
        media: 'text-left justify-start hover:text-primary',
        row: 'h-auto w-full justify-start text-left whitespace-normal wrap-anywhere py-2 px-2 hover:bg-accent aria-pressed:bg-accent aria-pressed:text-accent-foreground',
        link: 'text-primary hover:underline underline-offset-4 whitespace-normal h-auto tabular-nums',
        destructive: 'bg-destructive/10 hover:bg-destructive/15 text-destructive',
      },
      size: {
        default: 'h-9 px-3.5',
        sm: 'h-8 gap-1.5 px-3 text-xs',
        lg: 'h-10 px-5',
        auto: 'h-auto py-0.5 px-1',
        'icon-sm': 'size-8',
      },
    },
    defaultVariants: {
      variant: 'default',
      size: 'default',
    },
  });

  export type ButtonVariant = VariantProps<typeof buttonVariants>['variant'];
  export type ButtonSize = VariantProps<typeof buttonVariants>['size'];

  export type ButtonProps = WithElementRef<HTMLButtonAttributes> &
    WithElementRef<HTMLAnchorAttributes> & {
      variant?: ButtonVariant;
      size?: ButtonSize;
    };
</script>

<script lang="ts">
  let {
    class: className,
    variant = 'default',
    size = 'default',
    ref = $bindable(null),
    href = undefined,
    type = 'button',
    disabled,
    children,
    ...restProps
  }: ButtonProps = $props();
</script>

{#if href}
  <a
    bind:this={ref}
    data-slot="button"
    class={cn(buttonVariants({ variant, size }), className)}
    href={disabled ? undefined : href}
    aria-disabled={disabled}
    role={disabled ? 'link' : undefined}
    tabindex={disabled ? -1 : undefined}
    {...restProps}
  >
    {@render children?.()}
  </a>
{:else}
  <button
    bind:this={ref}
    data-slot="button"
    class={cn(buttonVariants({ variant, size }), className)}
    {type}
    {disabled}
    {...restProps}
  >
    {@render children?.()}
  </button>
{/if}
