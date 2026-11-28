<div align="center">
  <img src="../assets/logo.png" alt="SlothSpace Logo" width="108" height="108" />

  <h1>SlothSpace</h1>

  <p><strong>저장 공간이 어디로 갔는지 한눈에 파악하고, 안전하게 되찾으세요.</strong></p>
  <p><em>See where your storage went, and reclaim it safely.</em></p>
  <p>Tauri 2, Rust, React 19로 구축된 로컬 우선(Local-First) Windows 저장 공간 시각화 및 설명 가능한 공간 관리 데스크톱 도구입니다.</p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml"><img src="https://github.com/TreeHey/SlothSpace/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
    <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-MIT-3ca675.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2011%20x64%20(NTFS)-0078D4.svg" alt="Windows 11 x64 (NTFS)" />
    <img src="https://img.shields.io/badge/rust-1.88%2B%20%7C%20unsafe%20forbid-DEA584.svg" alt="Rust 1.88+" />
    <a href="../BASIC_RELEASE_CANDIDATE_REPORT.md"><img src="https://img.shields.io/badge/status-0.1.0%20Preview%20(Read--Only)-58b88a.svg" alt="0.1.0 Preview" /></a>
  </p>

  <p>
    <a href="../../README.md">English</a> ·
    <a href="../../README.zh-CN.md">简体中文</a> ·
    <a href="./README.zh-TW.md">繁體中文</a> ·
    <a href="./README.ja.md">日本語</a> ·
    <strong>한국어</strong>
  </p>

  <p>
    <a href="https://github.com/TreeHey/SlothSpace/releases"><strong>⬇ 0.1.0 Preview 다운로드 · 포터블 ZIP (Windows 11 x64, 무설치)</strong></a>
    &nbsp;·&nbsp;
    <a href="../release/RELEASE_NOTES_0.1.0_PREVIEW.md">릴리스 노트</a>
    &nbsp;·&nbsp;
    <a href="../BASIC_RELEASE_CANDIDATE_REPORT.md">후보 검증 보고서</a>
  </p>
</div>

> [!NOTE]
> **`0.1.0 Preview` 첫 배포 안내 (읽기 전용 · 코드 미서명 고지)**
> 첫 프리뷰에서는 **Windows 11 x64 (NTFS)** 환경에서 실행 및 대용량 볼륨 검증을 마친 무설치 포터블 `SlothSpace-0.1.0-portable-x64.zip`을 우선 권장합니다(NSIS 설치 프로그램은 격리 VM 검증 후 정식 안내 예정). Authenticode 서명이 적용되지 않았으므로 실행 전 `SHA256SUMS.txt` 해시와 `BUILD_MANIFEST.txt` 소스 커밋을 확인하세요.

<div align="center">
  <img src="../assets/demo-workflow.gif" alt="SlothSpace Windows 11 네이티브 워크플로 데모" width="100%" />
  <p><sub><em>Windows 11 x64 실제 구동 데모 (약 18초): 폴더 선택 → Space Map 호버 공명 → 드릴다운 → <code>Ctrl+K</code> 즉시 검색 → 파일 탐색기에서 위치 확인 → 재스캔.</em></sub></p>
</div>

<details>
  <summary><strong>다크 / 라이트 테마 정적 Space Map 쇼케이스 보기</strong></summary>
  <br />
  <div align="center">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="../assets/hero-en-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="../assets/hero-en-light.png" />
      <img src="../assets/hero-en-dark.png" alt="SlothSpace Space Map" width="100%" />
    </picture>
    <p><sub><em>Windows 11 네이티브 Tauri 창에서 실행된 샘플 Space Map (GitHub 다크/라이트 테마 자동 대응).</em></sub></p>
  </div>
</details>

---

## 왜 SlothSpace인가요?

기존 디스크 유틸리티는 용량만 나열할 뿐 출처와 영향을 설명하지 못하는 복잡한 트리 뷰이거나, 알 수 없는 파일을 무조건 '정크'로 분류해 영구 삭제를 유도하는 공격적인 '원클릭 클리너'인 경우가 많습니다. **SlothSpace**는 검증 가능한 투명성과 안전을 최우선으로 설계되었습니다.

- **완전한 로컬 우선 & 제로 텔레메트리**: 계정 없음, 클라우드 동기화 없음, 외부 네트워크 전송 제로(엄격한 Tauri CSP `default-src 'self'`). 파일 경로와 스캔 데이터는 절대 외부로 전송되지 않습니다.
- **정밀한 공간 인터페이스와 3방향 공명 인터랙션**: 차분한 미네랄/보태니컬 색조의 Bento 트리맵, 하위 디렉터리 중첩 프리뷰, 스프링 기반 드릴다운 전환, 그리고 **디렉터리 트리 ⇄ 상단 구성 리본 ⇄ 공간 캔버스** 간의 양방향 실시간 호버 하이라이트를 제공합니다.
- **정직한 파일시스템 시맨틱**: 논리 크기와 NTFS 실제 할당 크기를 구분하고 동일 볼륨 내 하드링크 중복 집계를 방지합니다. 기본적으로 리파스 포인트(정션/심볼릭 링크)를 따라가지 않으며 접근 거부나 미완료 경로를 투명하게 표시합니다.
- **제한된 메모리 인덱스(`ScanTree`)**: Rust 기반의 컴팩트 CSR 아레나 인덱스와 제한된 프리뷰 스트리밍을 통해 수백만 개의 항목이 있는 대용량 볼륨에서도 안정적인 메모리 사용량과 즉각적인 취소를 보장합니다.
- **실행 전 설명 및 보호 원칙**: 로드맵의 모든 변경 작업은 `cleanup-engine`, `Space Guard`, 사전 미리보기 확인 및 Windows 휴지통 복구 경계를 거치며 영구 삭제나 임의 셸 명령을 사용하지 않습니다.

---

## 현재 배포 상태 및 로드맵

> [!IMPORTANT]
> **현재 배포 채널: `0.1.0 Preview` (읽기 전용 저장 공간 분석판)**
> 메인테이너 정책([`docs/BASIC_RELEASE_PLAN.md`](../BASIC_RELEASE_PLAN.md))에 따라 첫 번째 `0.1.0 Preview` 빌드는 **읽기 전용(Read-Only)** 범위로 제공됩니다(Cargo `default = []`). 기본 바이너리에서는 16개의 정리 및 실험용 IPC 명령이 컴파일 타임에 제외되며 SQLite 데이터베이스도 생성하지 않습니다.

| 마일스톤    | 범위                                                                                                              | 저장소 구현 상태                              | `0.1.0 Preview` 기본 빌드 |
| :---------- | :---------------------------------------------------------------------------------------------------------------- | :-------------------------------------------- | :------------------------ |
| **M0–M2**   | Win32 읽기 전용 스캔, Space Map, 검색/필터, 파일 탐색기 위치 열기, 재스캔, 다크/라이트 테마 및 키보드 접근성 목록 | 검수 완료                                     | **프리뷰 기본 활성화**    |
| **M3**      | `Cleanup Basket` 미리보기, `Space Guard`, Windows 휴지통 연동 및 SQLite 감사 로그                                 | 검수 완료 (`--features cleanup-basket`)       | 컴파일 타임 비활성화      |
| **M4A**     | 비식별 읽기 전용 `pnpm` / `Cargo` 워크플로 저장소 설명                                                            | 실험적 구현 완료                              | 컴파일 타임 비활성화      |
| **M4B–M4C** | Windows 설치/포터블 앱 소유권 증거, 서명 검증 및 공식 제거 도구 연동                                              | 진행 중 ([`M4B_STATUS.md`](../M4B_STATUS.md)) | 후속 릴리스 예정          |
| **M5–M6**   | 스냅샷 비교, `Timeline` 이력 재생 및 정식 출시 검증 매트릭스                                                      | 계획 및 준비 중                               | 정식 버전 목표            |

---

## 빠른 시작

### 필수 요구 사항

- **OS 및 파일시스템**: **Windows 11 x64 (NTFS)** 실기기 검증 완료 + Microsoft Edge WebView2 Runtime (_Windows 10 x64 및 exFAT/ReFS는 M6 검증 대상_)
- **Node.js** `>= 20.19.0`, **pnpm** `>= 10.0.0`, **Rust** `>= 1.88` (MSVC 툴체인)

```powershell
# 의존성 설치
pnpm.cmd install --frozen-lockfile

# 웹 UI 프로토타입 실행 (샘플 데이터 전용)
pnpm.cmd dev

# 네이티브 Tauri 데스크톱 앱 실행 (기본 읽기 전용 모드)
pnpm.cmd dev:tauri

# 포터블 ZIP 및 NSIS 설치 파일 빌드
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-portable.ps1
```

---

## 문서 및 커뮤니티 거버넌스

- **문서 허브**: [`docs/README.md`](../README.md)
- **기여 가이드**: [`CONTRIBUTING.md`](../../CONTRIBUTING.md)
- **보안 정책 및 취약점 제보**: [`SECURITY.md`](../../SECURITY.md) · [`PRIVACY.md`](../../PRIVACY.md)
- **행동 강령**: [`CODE_OF_CONDUCT.md`](../../CODE_OF_CONDUCT.md)
- **라이선스**: [MIT License](../../LICENSE)
