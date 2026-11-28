param(
  [int]$Port = 9222,
  [int]$FrameCount = 240,
  [double]$DeviceScaleFactor = 1,
  [string]$ScreenshotPath = ""
)

$ErrorActionPreference = "Stop"
$targets = Invoke-RestMethod "http://127.0.0.1:$Port/json/list"
$target = $targets | Where-Object { $_.type -eq "page" -and $_.title -eq "SlothSpace" } | Select-Object -First 1
if (-not $target) {
  throw "No SlothSpace WebView2 page was found on localhost port $Port."
}

$socket = New-Object System.Net.WebSockets.ClientWebSocket
$cancellation = [System.Threading.CancellationToken]::None
[void]$socket.ConnectAsync([Uri]($target.webSocketDebuggerUrl), $cancellation).GetAwaiter().GetResult()
$script:requestId = 0

function Invoke-Cdp {
  param(
    [Parameter(Mandatory = $true)][string]$Method,
    [hashtable]$Params = @{}
  )

  $script:requestId += 1
  $id = $script:requestId
  $payload = @{ id = $id; method = $Method; params = $Params } | ConvertTo-Json -Compress -Depth 12
  $bytes = [System.Text.Encoding]::UTF8.GetBytes($payload)
  $segment = New-Object System.ArraySegment[byte] -ArgumentList @(, $bytes)
  [void]$socket.SendAsync(
    $segment,
    [System.Net.WebSockets.WebSocketMessageType]::Text,
    $true,
    $cancellation
  ).GetAwaiter().GetResult()

  while ($true) {
    $message = New-Object System.Text.StringBuilder
    do {
      $buffer = New-Object byte[] 1048576
      $receiveSegment = New-Object System.ArraySegment[byte] -ArgumentList @(, $buffer)
      $received = $socket.ReceiveAsync($receiveSegment, $cancellation).GetAwaiter().GetResult()
      if ($received.MessageType -eq [System.Net.WebSockets.WebSocketMessageType]::Close) {
        throw "WebView2 closed the DevTools connection."
      }
      [void]$message.Append([System.Text.Encoding]::UTF8.GetString($buffer, 0, $received.Count))
    } while (-not $received.EndOfMessage)

    $response = $message.ToString() | ConvertFrom-Json
    if ($response.id -ne $id) {
      continue
    }
    if ($response.error) {
      throw "CDP $Method failed: $($response.error.message)"
    }
    return $response.result
  }
}

$expression = @"
(async () => {
  const twoFrames = () => new Promise((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(resolve))
  );
  const percentile = (values, ratio) => {
    const ordered = [...values].sort((left, right) => left - right);
    return ordered[Math.min(ordered.length - 1, Math.ceil(ordered.length * ratio) - 1)] ?? 0;
  };
  const round = (value) => Number(value.toFixed(3));

  if (!document.querySelector('canvas[aria-label*="空间地图"]')) {
    const demo = [...document.querySelectorAll('button')]
      .find((button) => button.textContent?.includes('示例'));
    if (!demo) throw new Error('The deterministic sample entry was not found.');
    demo.click();
    await twoFrames();
  }

  const scale = document.querySelector('select[aria-label="合成数据规模"]');
  if (!scale) throw new Error('The synthetic scale selector was not found.');
  scale.value = 'medium';
  scale.dispatchEvent(new Event('change', { bubbles: true }));
  await twoFrames();
  await twoFrames();
  const switchStarted = performance.now();
  scale.value = 'pathological';
  scale.dispatchEvent(new Event('change', { bubbles: true }));
  await twoFrames();
  await twoFrames();
  const scaleLab = [...document.querySelectorAll('.tree-row')]
    .find((button) => button.textContent?.includes('Synthetic Scale Lab'));
  if (!scaleLab) throw new Error('The synthetic scale lab directory was not found.');
  scaleLab.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, detail: 2 }));
  await twoFrames();
  await twoFrames();
  const switchSettledMs = performance.now() - switchStarted;

  const canvas = document.querySelector('canvas[aria-label*="空间地图"]');
  if (!canvas) throw new Error('The Space Map canvas was not found.');
  canvas.focus();
  const intervals = [];
  const dispatchTimes = [];
  let previous = await new Promise(requestAnimationFrame);
  for (let index = 0; index < $FrameCount; index += 1) {
    const now = await new Promise(requestAnimationFrame);
    intervals.push(now - previous);
    previous = now;
    if (index % 3 === 0) {
      const started = performance.now();
      canvas.dispatchEvent(new KeyboardEvent('keydown', {
        key: index % 2 === 0 ? 'ArrowRight' : 'ArrowLeft',
        bubbles: true,
      }));
      dispatchTimes.push(performance.now() - started);
    }
  }

  const p50 = percentile(intervals, 0.5);
  const p95 = percentile(intervals, 0.95);
  return {
    dataset: scale.selectedOptions[0]?.textContent?.trim() ?? scale.value,
    logicalNodeCount: 1000000,
    canvasAriaLabel: canvas.getAttribute('aria-label'),
    viewportCssPixels: String(innerWidth) + 'x' + String(innerHeight),
    devicePixelRatio,
    frames: intervals.length,
    keyboardEvents: dispatchTimes.length,
    switchToMeasuredStateMs: round(switchSettledMs),
    frameIntervalMs: {
      p50: round(p50),
      p95: round(p95),
      maximum: round(Math.max(...intervals)),
      over20ms: intervals.filter((value) => value > 20).length,
      over34ms: intervals.filter((value) => value > 34).length,
      estimatedFpsFromP50: round(p50 > 0 ? 1000 / p50 : 0),
    },
    keyboardDispatchMs: {
      p50: round(percentile(dispatchTimes, 0.5)),
      p95: round(percentile(dispatchTimes, 0.95)),
      maximum: round(Math.max(...dispatchTimes)),
    },
    reducedMotionMedia: matchMedia('(prefers-reduced-motion: reduce)').matches,
    activeElement: document.activeElement?.tagName ?? null,
  };
})()
"@

try {
  [void](Invoke-Cdp -Method "Runtime.enable")
  if ($DeviceScaleFactor -ne 1) {
    $viewport = Invoke-Cdp -Method "Runtime.evaluate" -Params @{
      expression = "({ width: innerWidth, height: innerHeight })"
      returnByValue = $true
    }
    [void](Invoke-Cdp -Method "Emulation.setDeviceMetricsOverride" -Params @{
      width = [int]$viewport.result.value.width
      height = [int]$viewport.result.value.height
      deviceScaleFactor = $DeviceScaleFactor
      mobile = $false
    })
  }
  $result = Invoke-Cdp -Method "Runtime.evaluate" -Params @{
    expression = $expression
    awaitPromise = $true
    returnByValue = $true
  }
  if ($result.exceptionDetails) {
    $details = $result.exceptionDetails | ConvertTo-Json -Compress -Depth 12
    throw "WebView2 benchmark expression failed: $details"
  }
  if ($ScreenshotPath) {
    $capture = Invoke-Cdp -Method "Page.captureScreenshot" -Params @{
      format = "png"
      fromSurface = $true
    }
    [System.IO.File]::WriteAllBytes(
      [System.IO.Path]::GetFullPath($ScreenshotPath),
      [System.Convert]::FromBase64String($capture.data)
    )
  }
  $result.result.value | ConvertTo-Json -Depth 12
}
finally {
  if ($DeviceScaleFactor -ne 1 -and $socket.State -eq [System.Net.WebSockets.WebSocketState]::Open) {
    [void](Invoke-Cdp -Method "Emulation.clearDeviceMetricsOverride")
  }
  if ($socket.State -eq [System.Net.WebSockets.WebSocketState]::Open) {
    [void]$socket.CloseAsync(
      [System.Net.WebSockets.WebSocketCloseStatus]::NormalClosure,
      "M2 benchmark complete",
      $cancellation
    ).GetAwaiter().GetResult()
  }
  $socket.Dispose()
}
