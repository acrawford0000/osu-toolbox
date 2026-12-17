<script lang="ts">
  import { retryRules as rules } from '@osu-toolbox/score-queries';
  import { Dialog, LabelValue as Text, Layout, Note } from '@osu-toolbox/ui';
</script>

<Dialog
  trigger="How retry recommendations work"
  icon="CircleQuestionMark"
  iconOnly
  variant="ghost"
  title="How retry recommendations work"
  description="Each map revision gets one spot. The selected player, mode, collection and goal determine which plays qualify."
  wide
>
  <Layout kind="tight">
    <Text><strong>PP · Improve your score</strong></Text>
    <Note>
      A full combo must offer an estimated PP gain. We look for plays short of a full combo with at
      least {rules.ppAccuracy}% accuracy and up to {rules.maxMisses} misses. With zero misses, you need
      at least {rules.comboPercent}% of the maximum combo.
    </Note>
  </Layout>
  <Layout kind="tight">
    <Text><strong>SS · Aim for perfect accuracy</strong></Text>
    <Note>
      You need at least {rules.ssAccuracy}% accuracy, under 100%, with a recorded imperfect
      judgment. A full combo can still qualify. PP gain has no effect on this goal.
    </Note>
  </Layout>
  <Layout kind="tight">
    <Text><strong>What moves a play up?</strong></Text>
    <Note>
      Repeated close attempts with the same settings count up to {rules.repeatCap} times. Fewer misses,
      higher accuracy, a longer combo and more recent plays help. Maps near your difficulty limit get
      a boost. For PP, estimated gains count up to {rules.gainCap} pp.
    </Note>
  </Layout>
  <Layout kind="tight">
    <Text><strong>How is difficulty estimated?</strong></Text>
    <Note>
      For similar speeds and mods, we look for full combos or close plays with at least
      {rules.strongAccuracy}% accuracy on {rules.minDistinctMaps} different maps in {rules.recentDays}
      days. Each map counts once. The limit is the 70th percentile of those star ratings plus
      {rules.defaultMargin}★. The last {rules.currentDays} days can lower it. With fewer maps, there’s
      no automatic limit.
    </Note>
  </Layout>
  <Layout kind="tight">
    <Text><strong>Why did a map disappear?</strong></Text>
    <Note>
      Pinned maps leave the suggestions. A later higher PP score clears that PP target. An SS clears
      the SS goal with matching settings. Two rough attempts after your last close play can also
      hide it temporarily.
    </Note>
  </Layout>
</Dialog>
