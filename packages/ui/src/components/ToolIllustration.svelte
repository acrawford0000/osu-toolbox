<script lang="ts">
  import type { ToolIllustration } from '../home';
  let { illustration, class: className }: { illustration: ToolIllustration; class: string } =
    $props();
</script>

<svg aria-hidden="true" viewBox="0 0 428 304" fill="none" class={className}>
  {#if illustration === 'collections'}
    <g stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="4">
      <path
        d="M34 237V50Q34 28 56 28H141L175 66H340Q362 66 362 88V237Z"
        fill="currentColor"
        fill-opacity=".12"
      />
      <g transform="rotate(-6 207 157)">
        <rect x="80" y="63" width="258" height="180" rx="16" fill="var(--card)" />
        {#each [89, 130, 171] as y (y)}
          <circle cx="117" cy={y} r="16" stroke-width="3" />
          <circle cx="117" cy={y} r="7" fill="currentColor" />
          <path d={'M150 ' + y + 'h145'} stroke-width="6" opacity=".75" />
          <path d={'M150 ' + (y + 12) + 'h86'} opacity=".4" />
        {/each}
      </g>
      <path
        d="M34 237 45 214Q52 199 71 199H371Q393 199 385 219L374 244Q367 259 348 259H56Q34 259 34 237Z"
        fill="var(--card)"
      />
      <path d="M177 229h68" stroke-width="7" opacity=".6" />
    </g>
  {:else if illustration === 'skills'}
    <g
      transform="translate(212 151)"
      stroke="currentColor"
      stroke-linejoin="round"
      stroke-width="4"
    >
      {#each [1, 0.68, 0.35] as scale (scale)}
        <path
          transform={'scale(' + scale + ')'}
          d="M0-137 119-68V68L0 137-119 68V-68Z"
          opacity=".55"
        />
      {/each}
      <path d="M0-137V137M-119-68 119 68M-119 68 119-68" opacity=".4" />
      <path
        d="M0-117 64-37 113 65 0 86-99 57-48-28Z"
        fill="currentColor"
        fill-opacity=".23"
        stroke-width="6"
      />
      {#each [[0, -117], [64, -37], [113, 65], [0, 86], [-99, 57], [-48, -28]] as point (point[1])}
        <circle cx={point[0]} cy={point[1]} r="10" fill="var(--card)" />
      {/each}
    </g>
  {:else if illustration === 'download'}
    <g stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="5">
      <g transform="rotate(-7 180 132)">
        {#each [40, 113, 186] as y (y)}
          <rect x="39" {y} width="256" height="58" rx="16" fill="var(--card)" />
          <circle cx="75" cy={y + 29} r="13" fill="currentColor" fill-opacity=".4" />
          <path d={'M110 ' + (y + 23) + 'h112m-112 15h67'} opacity=".8" />
        {/each}
      </g>
      <circle cx="302" cy="182" r="89" fill="var(--card)" />
      <circle cx="302" cy="182" r="76" fill="currentColor" fill-opacity=".15" opacity=".7" />
      <path d="M302 130v91m-38-38 38 38 38-38" stroke-width="13" />
    </g>
  {:else if illustration === 'lyrics'}
    <g stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="5">
      <g transform="rotate(-5 196 147)">
        <rect x="35" y="49" width="308" height="196" rx="25" fill="var(--card)" />
        <path d="M74 86h156M74 177h128M74 206h92" stroke-width="8" opacity=".45" />
        <rect
          x="54"
          y="107"
          width="239"
          height="42"
          rx="10"
          fill="currentColor"
          fill-opacity=".2"
        />
        <path d="M74 128h106m20 0h51" stroke-width="8" />
      </g>
      <path d="M257 226V118l113-26v109" stroke="var(--card)" stroke-width="27" />
      <path d="M257 226V118l113-26v109M257 150l113-26" stroke-width="12" />
      {#each [[223, 233], [336, 208]] as point (point[0])}
        <ellipse cx={point[0]} cy={point[1]} rx="35" ry="25" fill="var(--card)" stroke-width="10" />
      {/each}
    </g>
  {:else if illustration === 'tournament'}
    <g stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="6">
      <path d="M24 80h53v128H24m53-64h72M404 80h-53v128h53m-53-64h-72" opacity=".65" />
      <path d="M155 76h-46q0 84 75 84M273 76h46q0 84-75 84" fill="var(--card)" />
      <path d="M214 192v45m-59 23h118l-18-23h-82Z" fill="var(--card)" />
      <path d="M139 42h150q0 147-75 151-75-4-75-151Z" fill="var(--card)" />
      <path
        d="M214 67l13 26 29 4-21 21 5 29-26-14-26 14 5-29-21-21 29-4Z"
        fill="currentColor"
        fill-opacity=".5"
        stroke-width="4"
      />
    </g>
  {:else if illustration === 'medals'}
    <g stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="4">
      <path d="M151 160 101 277 151 262 177 296 219 184" fill="currentColor" fill-opacity=".16" />
      <path d="M263 160 313 277 263 262 237 296 195 184" fill="currentColor" fill-opacity=".16" />
      <circle cx="207" cy="119" r="112" stroke-width="2" stroke-dasharray="3 9" opacity=".4" />
      <circle cx="207" cy="119" r="94" stroke-width="5" fill="var(--card)" />
      <circle cx="207" cy="119" r="77" fill="currentColor" fill-opacity=".1" />
      <path
        d="M207 67 222 100 259 105 232 131 239 168 207 150 175 168 182 131 155 105 192 100Z"
        fill="currentColor"
        stroke-width="6"
      />
      <path d="M56 85v26m-13-13h26M355 145v26m-13-13h26M337 45v16m-8-8h16M80 182v16m-8-8h16" />
    </g>
  {:else if illustration === 'recordings'}
    <g stroke="currentColor" stroke-linejoin="round" stroke-width="4">
      {#each [12, -7] as angle (angle)}
        <g transform={'rotate(' + angle + ' 208 152)'}>
          <rect x="50" y="53" width="316" height="198" rx="14" fill="var(--card)" />
          <path d="M50 85H366M50 219H366" />
          <path d="M65 69h288M65 235h288" stroke-width="13" stroke-dasharray="18 12" />
        </g>
      {/each}
      <circle cx="208" cy="152" r="53" fill="currentColor" fill-opacity=".1" />
      <path d="M194 125 235 152 194 179Z" fill="currentColor" stroke-width="6" />
    </g>
  {:else if illustration === 'audit'}
    <g stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="4">
      <g transform="rotate(-6 162 152)">
        <path d="M62 50Q62 28 84 28H214L272 86V252Q272 274 250 274H84Q62 274 62 252Z" />
        <path d="M214 28V86H272" fill="currentColor" fill-opacity=".16" />
        {#each [95, 153, 211] as y (y)}
          <circle cx="103" cy={y} r="14" stroke-width="3" />
          <path d={'M135 ' + y + 'h60'} stroke-width="6" opacity=".6" />
        {/each}
      </g>
      <path d="M314 210 378 274" stroke-width="24" />
      <circle cx="257" cy="153" r="84" fill="var(--card)" stroke-width="6" />
      <circle cx="257" cy="153" r="69" fill="currentColor" fill-opacity=".1" stroke-width="2" />
      <path d="M221 154 246 179 294 128" stroke-width="12" />
    </g>
  {:else if illustration === 'studio'}
    <g transform="rotate(-12 220 150)" stroke="currentColor">
      {#each [0, 1, 2] as i (i)}
        <rect
          x={50 + i * 40}
          y={82 - i * 19}
          width="206"
          height="181"
          rx="22"
          fill="var(--card)"
          stroke-width="2"
          opacity={0.45 + i * 0.27}
        />
      {/each}
      <circle cx="233" cy="135" r="62" stroke-width="3" /><circle
        cx="233"
        cy="135"
        r="45"
        fill="currentColor"
        opacity=".4"
      />
      <path
        d="M270 159 288 219 305 196 334 188Z"
        fill="currentColor"
        stroke-linejoin="round"
        stroke-width="6"
      />
    </g>
  {:else if illustration === 'replay'}
    <g stroke="currentColor" stroke-linecap="round">
      <path
        d="M14 202 Q60 80 110 116 T270 94 Q324 23 392 86"
        opacity=".55"
        stroke-width="5"
        stroke-dasharray="3 13"
      />
      <circle cx="187" cy="138" r="107" stroke-width="2" opacity=".28" />
      <circle cx="187" cy="138" r="76" stroke-width="5" class="fill-card" />
      <circle cx="187" cy="138" r="69" fill="currentColor" opacity=".1" />
      <path
        d="m168 102 56 36-56 36z"
        stroke-linejoin="round"
        stroke-width="7"
        fill="currentColor"
      />
      <circle cx="327" cy="54" r="13" stroke-width="5" class="fill-card" />
      <path d="M15 268H395" stroke-width="5" opacity=".2" />
      <path d="M15 268H242" stroke-width="5" />
      <circle cx="242" cy="268" r="11" fill="currentColor" />
    </g>
  {:else if illustration === 'chart'}
    <g stroke="currentColor" stroke-width="2">
      {#each [60, 120, 180, 240] as y (y)}<path d={'M12 ' + y + 'h388'} opacity=".16" />{/each}
      <path
        d="M22 222 88 212 153 155 202 163 272 98 340 85 412 38"
        stroke-width="6"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M22 160 88 145 153 181 202 188 272 145 340 160 412 111"
        stroke-width="5"
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke="var(--chart-1)"
        opacity=".75"
      />
      <path d="M272 26V269" stroke-dasharray="5 8" />
      <circle cx="272" cy="98" r="15" fill="var(--card)" stroke-width="5" />
      <circle
        cx="272"
        cy="145"
        r="12"
        fill="var(--card)"
        stroke="var(--chart-1)"
        stroke-width="5"
      />
    </g>
  {:else if illustration === 'atlas'}
    <g stroke="currentColor" stroke-linejoin="round">
      <path
        d="M30 75 151 26 270 74 391 26V226L270 275 151 227 30 275Z"
        stroke-width="4"
        fill="currentColor"
        fill-opacity=".05"
      />
      <path d="M151 26V227M270 74V275" opacity=".42" stroke-width="3" />
      <path
        d="M79 194C121 120 189 187 204 136S295 87 332 128"
        stroke-width="4"
        stroke-dasharray="6 9"
        stroke-linecap="round"
      />
      {#each [[79, 194], [204, 136], [332, 128]] as point (point[0])}
        <circle cx={point[0]} cy={point[1]} r="27" fill="var(--card)" stroke-width="3" />
        <circle cx={point[0]} cy={point[1]} r="12" fill="currentColor" />
      {/each}
    </g>
  {:else if illustration === 'timing'}
    <g stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
      {#each [62, 122, 182, 242] as y (y)}
        <path d={'M22 ' + y + 'h362'} stroke-width="3" opacity=".22" />
      {/each}
      <path d="M228 24V280" stroke-width="3" stroke-dasharray="5 8" opacity=".75" />
      {#each [[58, 62], [228, 62], [338, 62], [120, 122], [286, 122], [78, 182], [294, 182], [158, 242], [228, 242], [368, 242]] as point (point.join(','))}
        <circle cx={point[0]} cy={point[1]} r="11" fill="var(--card)" stroke-width="4" />
      {/each}
      <path
        d="M58 122h62M131 182h40M289 242h35"
        stroke="var(--chart-1)"
        stroke-width="12"
        opacity=".75"
      />
      <circle cx="228" cy="182" r="53" fill="currentColor" opacity=".09" />
      <circle cx="228" cy="182" r="36" stroke-width="4" fill="var(--card)" />
      <path d="m212 181 11 11 21-23" stroke-width="7" />
      <path d="m217 19 11 12 11-12Z" fill="currentColor" />
    </g>
  {:else}
    <circle cx="245" cy="150" r="147" fill="currentColor" opacity=".035" />
    <g stroke="currentColor">
      <circle cx="245" cy="150" r="120" opacity=".12" />

      <circle cx="245" cy="150" r="173" opacity=".15" stroke-dasharray="3 7" />
      <path
        d="M51 206 166 95Q207 54 248 96L332 184"
        stroke-width="72"
        stroke-linecap="round"
        opacity=".09"
      />
      <path
        d="M51 206 166 95Q207 54 248 96L332 184"
        stroke-dasharray="3 9"
        stroke-linecap="round"
        stroke-width="3"
        opacity=".6"
      />
      {#each [[51, 206], [207, 78], [332, 184]] as point (point[0])}
        <g transform={'translate(' + point.join(' ') + ')'}>
          <circle r="47" opacity=".3" />
          <circle r="35" fill="var(--card)" stroke-width="2.5" />
          <circle r="28" fill="currentColor" opacity=".16" />
          <circle r="8" fill="currentColor" />
        </g>
      {/each}
      <circle cx="332" cy="184" r="65" opacity=".55" />
      <path
        d="M140 228v18m-9-9h18M311 48v12m-6-6h12M74 74v10m-5-5h10"
        stroke-width="3"
        stroke-linecap="round"
      />
    </g>
  {/if}
</svg>
