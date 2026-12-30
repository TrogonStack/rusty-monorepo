# Changelog

## [0.5.1](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.5.0...trogon_dylint_lints@v0.5.1) (2026-12-30)


### Bug Fixes

* **dylint:** Stop crashing on test helpers with array fields ([#486](https://github.com/TrogonStack/rusty-monorepo/issues/486)) ([5a18619](https://github.com/TrogonStack/rusty-monorepo/commit/5a186195a9cefcc5d2089f2b8d3a8fdec7adcc4e))

## [0.5.0](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.4.0...trogon_dylint_lints@v0.5.0) (2026-12-30)


### Features

* **dylint:** Add portable telemetry profile ([#453](https://github.com/TrogonStack/rusty-monorepo/issues/453)) ([7e1d47d](https://github.com/TrogonStack/rusty-monorepo/commit/7e1d47db59c0539be391dc6f7288c25d20e04572))
* **dylint:** Detect redundant error mapping ([#473](https://github.com/TrogonStack/rusty-monorepo/issues/473)) ([c993779](https://github.com/TrogonStack/rusty-monorepo/commit/c993779d93e476a365b149bb89988ba536101163))
* **dylint:** Detect redundant error mappings for thiserror structs ([#477](https://github.com/TrogonStack/rusty-monorepo/issues/477)) ([09b6d6f](https://github.com/TrogonStack/rusty-monorepo/commit/09b6d6f7f7f7c84adc7836d49c0e1b59e95bf756))
* **dylint:** Detect redundant field getters ([#462](https://github.com/TrogonStack/rusty-monorepo/issues/462)) ([d7edd3e](https://github.com/TrogonStack/rusty-monorepo/commit/d7edd3ed6f27c4f236eef04d0a00a1069c72a24e))
* **dylint:** Keep shared Rust types in separate files ([#443](https://github.com/TrogonStack/rusty-monorepo/issues/443)) ([1d40783](https://github.com/TrogonStack/rusty-monorepo/commit/1d40783312e037b3953d1001dd75c7ff36d2a384))
* **dylint:** Prefer integration tests for public behavior ([#363](https://github.com/TrogonStack/rusty-monorepo/issues/363)) ([89f374f](https://github.com/TrogonStack/rusty-monorepo/commit/89f374fc8768b164b8f6b76e7bba4e2e9b0f48e2))
* **trg:** Search MCP tools and call them from the shell ([#419](https://github.com/TrogonStack/rusty-monorepo/issues/419)) ([3708399](https://github.com/TrogonStack/rusty-monorepo/commit/3708399a6c761b23c247badc85cd157fd889681c))
* **trogon_claims:** Establish typed values and shared syntax ([#342](https://github.com/TrogonStack/rusty-monorepo/issues/342)) ([15120d3](https://github.com/TrogonStack/rusty-monorepo/commit/15120d3318a28aecedb4d138168e216151e4d5c1))


### Bug Fixes

* **dylint:** Address RUSTSEC-2026-0544 in the lint toolchain ([#446](https://github.com/TrogonStack/rusty-monorepo/issues/446)) ([8ccf77e](https://github.com/TrogonStack/rusty-monorepo/commit/8ccf77e68191fe88205f8dd26bbf5938248b96f9))
* **dylint:** Avoid false positives on diagnostic assertions ([#356](https://github.com/TrogonStack/rusty-monorepo/issues/356)) ([9c6892e](https://github.com/TrogonStack/rusty-monorepo/commit/9c6892e6e79b938d14a19f2f3b8c8d85093d076d))
* **dylint:** Keep tests that need test-only methods with their owner ([#445](https://github.com/TrogonStack/rusty-monorepo/issues/445)) ([8b150ed](https://github.com/TrogonStack/rusty-monorepo/commit/8b150edf43e55dc7ed4f28ec99da7562ef72c69b))

## [0.4.0](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.3.1...trogon_dylint_lints@v0.4.0) (2026-11-07)


### Features

* **dylint:** Enforce safer async and error boundaries ([#353](https://github.com/TrogonStack/rusty-monorepo/issues/353)) ([f34562b](https://github.com/TrogonStack/rusty-monorepo/commit/f34562b9edf0067fdbaa00df6380bd6a8cb0ad3d))

## [0.3.1](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.3.0...trogon_dylint_lints@v0.3.1) (2026-10-29)


### Bug Fixes

* **lints:** Follow clippy's move from master to main ([#289](https://github.com/TrogonStack/rusty-monorepo/issues/289)) ([68be8ab](https://github.com/TrogonStack/rusty-monorepo/commit/68be8abac399d645d61859561161e5430cc28991))

## [0.3.0](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.2.1...trogon_dylint_lints@v0.3.0) (2026-10-27)


### Features

* **trogon_dylint_lints:** Flag a literal template filled in with str::replace ([#282](https://github.com/TrogonStack/rusty-monorepo/issues/282)) ([e4a6e19](https://github.com/TrogonStack/rusty-monorepo/commit/e4a6e196bd8116bb97c024f2f807f214d1fe3cfd))
* **trogon_dylint_lints:** Flag a use statement that imports from more than one module ([#279](https://github.com/TrogonStack/rusty-monorepo/issues/279)) ([4e74942](https://github.com/TrogonStack/rusty-monorepo/commit/4e7494233d669d0d36330d509a4703ffece29c34))
* **trogon_dylint_lints:** Flag access to another crate's doc(hidden) items ([#284](https://github.com/TrogonStack/rusty-monorepo/issues/284)) ([71f5caf](https://github.com/TrogonStack/rusty-monorepo/commit/71f5caf0477ec02a0cc9a7215f0536fad9e0f2a1))
* **trogon_dylint_lints:** Flag an error replaced without being carried as a source ([#277](https://github.com/TrogonStack/rusty-monorepo/issues/277)) ([0e938d1](https://github.com/TrogonStack/rusty-monorepo/commit/0e938d11870a5ce2cf2a8a178cbb3c354e9ef8fc))
* **trogon_dylint_lints:** Flag an iterator chain built in a for loop header ([#283](https://github.com/TrogonStack/rusty-monorepo/issues/283)) ([b2bdfc3](https://github.com/TrogonStack/rusty-monorepo/commit/b2bdfc334dabba1ee0ff647023ecd81411c39ad9))
* **trogon_dylint_lints:** Flag an options struct that does not implement Default ([#281](https://github.com/TrogonStack/rusty-monorepo/issues/281)) ([bb3c25f](https://github.com/TrogonStack/rusty-monorepo/commit/bb3c25f57273a9e2f6f2e0aa81bfc65951facbd9))

## [0.2.1](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.2.0...trogon_dylint_lints@v0.2.1) (2026-10-14)


### Bug Fixes

* **trogon_dylint_lints:** Enforce the sibling test-file layout ([#252](https://github.com/TrogonStack/rusty-monorepo/issues/252)) ([6eca394](https://github.com/TrogonStack/rusty-monorepo/commit/6eca394444be07222bd77eae01d95b2689103642))

## [0.2.0](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.1.0...trogon_dylint_lints@v0.2.0) (2026-10-05)


### Features

* **trogon_dylint_lints:** Flag a new that is only a conversion into a newtype ([#232](https://github.com/TrogonStack/rusty-monorepo/issues/232)) ([f05a64f](https://github.com/TrogonStack/rusty-monorepo/commit/f05a64f370baf19d9d34cf15e892224bdc5a8468))

## [0.1.0](https://github.com/TrogonStack/rusty-monorepo/compare/trogon_dylint_lints@v0.0.1...trogon_dylint_lints@v0.1.0) (2026-09-17)


### Features

* **trogon_dylint_lints:** Make the policy rules something other workspaces can adopt ([#212](https://github.com/TrogonStack/rusty-monorepo/issues/212)) ([6f52158](https://github.com/TrogonStack/rusty-monorepo/commit/6f52158995295fc29e78a69ba52121871032b6d3))
