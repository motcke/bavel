# Line protocol for bavel-sim: set <base64 utf8> | get | quit. Prints "hwnd <n>" first.
param([ValidateSet('word','excel')] [string]$app)
$ErrorActionPreference = 'Stop'
function Out($s) { [Console]::Out.WriteLine($s); [Console]::Out.Flush() }
function Dec($b) { [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($b)) }
function Enc($s) { [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes([string]$s)) }
try {
  if ($app -eq 'word') {
    $o = New-Object -ComObject Word.Application; $o.Visible = $true
    $doc = $o.Documents.Add(); $o.Activate()
    Out ("hwnd " + $o.ActiveWindow.Hwnd)
  } else {
    $o = New-Object -ComObject Excel.Application; $o.Visible = $true
    $wb = $o.Workbooks.Add(); $ws = $wb.Worksheets.Item(1)
    Out ("hwnd " + $o.Hwnd)
  }
} catch { Out ("error " + $_.Exception.Message); exit 1 }
while ($true) {
  $line = [Console]::In.ReadLine(); if ($line -eq $null) { break }
  $p = $line.Split(' ', 2)
  try {
    switch ($p[0]) {
      'set' { $t = Dec $p[1]
              if ($app -eq 'word') { $doc.Content.Text = $t } else { $ws.Range('A1').Value2 = $t; $ws.Range('A1').Select() | Out-Null }
              Out 'ok' }
      'sel' { $a, $n = $p[1].Split(' ')
              if ($app -eq 'word') { $doc.Range([int]$a, [int]$a + [int]$n).Select() }
              Out 'ok' }
      'get' { if ($app -eq 'word') { $t = $doc.Content.Text } else { $t = $ws.Range('A1').Text }
              Out ('text ' + (Enc $t)) }
      'quit' { if ($app -eq 'word') { $doc.Close(0); $o.Quit() } else { $wb.Close($false); $o.Quit() }
               Out 'bye'; break }
    }
  } catch { Out ('error ' + $_.Exception.Message) }
}
