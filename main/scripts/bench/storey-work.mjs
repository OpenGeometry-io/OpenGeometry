export function checkStoreyWork(result, backend) {
  const first = result.firstSubmission;
  const settled = result.secondSubmission;
  const checks = [
    [result.backend === backend, 'requested backend was not used'],
    [result.walls === 200 && result.uniqueWalls === 200, 'wall count changed'],
    [result.openingsPerWall?.min === 4 && result.openingsPerWall?.max === 4, 'wall cuts changed'],
    [result.instances === 1000, 'rail instance count changed'],
    [result.failed === 0, 'geometry failures remain'],
    [result.renderFlushes <= 1, 'render flushed more than once'],
    [result.geometryCount >= 100 && result.geometryCount <= 600, 'geometry upload count changed'],
    [Number.isFinite(first?.triangles) && Number.isFinite(first?.calls), 'first submission missing'],
    [Number.isFinite(settled?.triangles) && Number.isFinite(settled?.calls), 'settled submission missing'],
    [first?.triangles >= 10000 && first?.calls === 1212, 'first view is blank or missing bodies'],
    [first?.triangles <= 2_000_000, 'first submission exceeds two million triangles'],
    [first?.triangles <= 15 * settled?.triangles, 'first submission exceeds settled ratio'],
    [settled?.triangles === 91992 && settled?.calls === 1212, 'settled scene coverage changed'],
    [result.representativePick?.ogId === 'storey-wall-0'
      && result.representativePick?.faceId === 25, 'representative wall picking changed'],
    [Number.isFinite(result.renderMs) && Number.isFinite(result.buildAndRenderMs)
      && Number.isFinite(result.settlementMs) && Number.isFinite(result.buildAndSecondSubmitMs),
    'render or readiness timing missing'],
  ];
  for (const [passed, message] of checks) {
    if (!passed) throw new Error(`${message}: ${JSON.stringify(result)}`);
  }
}
