'use client'


import { SegmentedControl, SegmentedControlItem } from '@ui-sdk/react/segmented-control'
import type { ReactNode } from 'react'

import { GlassLayer } from './glass-layer'
import { GlassLens } from './glass-lens'
import { DEFAULT_SURFACE, useGlassSurface, type GlassSurface } from './glass-surface'

export type GlassTabOption<T extends string> = { value: T; label: ReactNode; icon?: ReactNode; 'aria-label'?: string }

export type GlassTabsProps<T extends string> = {
  options: readonly GlassTabOption<T>[]
  value: T | null
  onValueChange: (value: T) => void
  'aria-label': string
  orientation?: 'horizontal' | 'vertical'
  name?: string
  surface?: GlassSurface
  size?: 'sm' | 'md' | 'lg'
  highlightClassName?: string
  className?: string
}

const TRACK = { pointerLight: false }

const COVERED = '[[data-glass-over-text]&]:bg-neutral-100/90 [[data-glass-over-text]&]:backdrop-blur-[3px] dark:[[data-glass-over-text]&]:bg-neutral-900/90'
const LABEL_OVER_TEXT = '[[data-glass-over-text]_&]:not-hover:text-neutral-600 dark:[[data-glass-over-text]_&]:not-hover:text-neutral-300'

const sizes = {
  sm: 'h-7 px-3 text-xs gap-1.5 [&_svg]:size-3.5',
  md: 'h-8 px-3.5 text-[13px] gap-1.5 [&_svg]:size-4',
  lg: 'h-10 px-4 text-sm gap-2 [&_svg]:size-4',
}

const stacked = {
  sm: 'rounded-[18px]',
  md: 'rounded-[20px]',
  lg: 'rounded-[24px]',
}

export function GlassTabs<T extends string>({
  options,
  value,
  onValueChange,
  orientation = 'horizontal',
  name,
  size = 'md',
  surface,
  highlightClassName,
  className = '',
  ...aria
}: GlassTabsProps<T>) {
  const glass = useGlassSurface(surface, highlightClassName || /(^|\s)!?bg-/.test(className) ? 'liquid' : DEFAULT_SURFACE)
  const frosted = glass !== 'liquid'
  const highlight = highlightClassName ?? (frosted ? 'bg-black/[0.075] dark:bg-black/[0.34]' : 'bg-white dark:bg-neutral-700')
  const vertical = orientation === 'vertical'
  const corners = /(^|\s)!?rounded-/.test(className) ? '' : vertical ? stacked[size] : 'rounded-full'
  return (
    <SegmentedControl<T>
      aria-label={aria['aria-label']}
      value={value}
      onValueChange={(next) => {
        if (next !== null) onValueChange(next)
      }}
      orientation={orientation}
      name={name}
      data-glass-host=""
      className={`relative isolate inline-flex ${vertical ? 'flex-col items-stretch' : 'items-center'} gap-1 ${corners} ${frosted ? 'bg-white/70 backdrop-blur-md dark:bg-neutral-800/70' : `bg-black/[0.05] dark:bg-white/[0.08] ${/(^|\s)!?bg-/.test(className) ? '' : COVERED}`} p-1 ${className}`}
    >
      
      {frosted && <GlassLayer surface={glass} swell={false} optics={TRACK} />}
      <GlassLens value={value} orientation={orientation} surface={glass} />
      {options.map((o) => {
        const selected = o.value === value
        return (
          <SegmentedControlItem
            key={o.value}
            value={o.value}
            aria-label={o['aria-label']}
            className={`relative inline-flex cursor-pointer items-center justify-center rounded-full font-semibold whitespace-nowrap transition-colors duration-200 outline-none [[data-glass-moving]_&]:transition-none select-none focus-visible:ring-2 focus-visible:ring-[#3291FF] [&_svg]:shrink-0 ${sizes[size]} ${
              frosted
                ? 'text-neutral-900 dark:text-white'
                : selected
                ? 'text-neutral-900 dark:text-white [[data-glass-traveling]_&]:text-neutral-500 dark:[[data-glass-traveling]_&]:text-neutral-400'
                : `text-neutral-500 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-white ${LABEL_OVER_TEXT}`
            }`}
          >
            {selected && (
              <span
                aria-hidden
                data-glass-highlight=""
                className={`absolute inset-0 rounded-full [[data-glass-moving]_&]:opacity-0 ${highlight}`}
              />
            )}
            {o.icon && <span className="relative z-20 flex">{o.icon}</span>}
            {o.label !== undefined && o.label !== null && o.label !== '' && <span className="relative z-20">{o.label}</span>}
          </SegmentedControlItem>
        )
      })}
    </SegmentedControl>
  )
}

export default GlassTabs
