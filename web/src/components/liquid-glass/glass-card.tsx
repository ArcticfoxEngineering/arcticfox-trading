'use client'


import { useMemo, type CSSProperties, type HTMLAttributes, type ReactNode } from 'react'

import { GlassLayer, type GlassMaterial, type GlassOptics } from './glass-layer'
import { useGlassSurface, type GlassLook, type GlassSurface } from './glass-surface'

export type GlassCardProps = {
  children?: ReactNode
  material?: GlassMaterial
  surface?: GlassSurface | 'clear'
  tintAmount?: 'clear' | 'default' | 'tinted' | number
  tintColor?: string
  adaptive?: boolean
  tint?: number
  blur?: number
  live?: boolean
  optics?: GlassOptics
  className?: string
} & Omit<HTMLAttributes<HTMLDivElement>, 'children' | 'className'>

const CARD_OPTICS: GlassOptics = {
  bendMode: 'radial',
  borderColor: '#000000',
  borderAlpha: 0,
  borderWidth: 0.95,
  outlineColor: '#000000',
  outlineAlpha: 0,
  outlineWidth: 0.1,
  frostMix: 1,
  frostEdge: 1,
  saturation: 1.5,
  refraction: 1,
  bendDepth: 0.7,
  bendCurve: 12,
  dispersion: 0,
  magnify: 0,
  light: 0,
  cursorLight: false,
  shadow: 0,
}
const SHADOW = '0 16.5px 36px rgba(0, 0, 0, 0.08), 0 26.4px 55.9px rgba(0, 0, 0, 0.08)'
const TINT = 0.85
const DARK = { tintColor: '#282828', tint: 0.62, borderColor: '#ffffff', borderAlpha: 0.45, outlineColor: '#000000', outlineAlpha: 0.17 }
const BLUR = 3

const fallback: Record<GlassMaterial, string> = {
  clear:
    'border border-transparent bg-white/(--glass-card-tint) text-neutral-900 backdrop-blur-(--glass-card-blur) backdrop-saturate-150 dark:border-white/45 dark:bg-[#282828]/(--glass-card-tint-dark) dark:text-white data-[glass-tone=dark]:text-white data-[glass-tone=light]:text-neutral-900',
  tinted: '',
}

const AMOUNT = { clear: 0, default: 0.5, tinted: 1 }

export function GlassCard({ children, material = 'clear', surface: ownSurface, tintAmount = 'default', tintColor, adaptive = true, tint, blur: ownBlur, live = false, optics, className = '', style, ...rest }: GlassCardProps) {
  const around = useGlassSurface(ownSurface === 'clear' ? undefined : ownSurface, tint === undefined && ownBlur === undefined && !optics ? 'frosted' : 'liquid')
  const surface = ownSurface === 'clear' ? ownSurface : around
  const made: GlassLook = { amount: typeof tintAmount === 'number' ? tintAmount : AMOUNT[tintAmount], color: tintColor, adaptive }
  const blur = ownBlur ?? BLUR
  const corners = /(^|\s)!?rounded-/.test(className) ? '' : 'rounded-[28px]'
  const look = {
    '--glass-card-tint': `${Math.min(1, Math.max(0, tint ?? TINT)) * 100}%`,
    '--glass-card-tint-dark': `${Math.min(1, Math.max(0, tint ?? DARK.tint)) * 100}%`,
    '--glass-card-blur': `${Math.max(0, blur)}px`,
  } as CSSProperties
  const glass = useMemo<GlassOptics>(
    () => ({
      ...CARD_OPTICS,
      ...optics,
      dark: {
        tintColor: DARK.tintColor,
        tint: tint ?? DARK.tint,
        borderColor: optics?.borderColor ?? DARK.borderColor,
        borderAlpha: optics?.borderAlpha ?? DARK.borderAlpha,
        outlineColor: optics?.outlineColor ?? DARK.outlineColor,
        outlineAlpha: optics?.outlineAlpha ?? DARK.outlineAlpha,
        ...optics?.dark,
      },
    }),
    [optics, tint],
  )
  return (
    <div data-glass-host="" className={`${corners} ${fallback[material]} ${className}`} style={{ ...look, ...style }} {...rest}>
      
      <GlassLayer material={material} surface={surface} darkSurface={surface === 'hybrid' ? 'liquid' : undefined} look={made} tint={tint ?? TINT} blur={blur} live={live} swell={false} optics={glass} />
      
      {((surface !== 'frosted' && surface !== 'clear') || material !== 'clear') && (
        <span
          aria-hidden
          className={`pointer-events-none absolute inset-0 rounded-[inherit] ${surface === 'hybrid' && material === 'clear' ? 'hidden dark:block [[data-glass-tone=dark]>&]:block [[data-glass-tone=light]>&]:hidden' : ''}`}
          style={{ zIndex: -2, boxShadow: SHADOW }}
        />
      )}
      {children}
    </div>
  )
}

export default GlassCard
