pipeline {
  agent { label 'linux' }

  options {
    timestamps()
    disableConcurrentBuilds()
    timeout(time: 45, unit: 'MINUTES')
    skipDefaultCheckout(true)
    buildDiscarder(logRotator(numToKeepStr: '20', artifactDaysToKeepStr: '7'))
  }

  environment {
    CI = 'true'
    NPM_CONFIG_CACHE = "${WORKSPACE}/.npm"
    MISE_YES = '1'
  }

  stages {
    stage('Checkout') {
      steps {
        checkout scm
      }
    }

    stage('Validate build source') {
      steps {
        script {
          if (env.CHANGE_ID?.trim()) {
            // Only PRs originating in this repository are eligible on the shared agent.
            // Forks must use an isolated runner. Jenkinsfile changes still require review.
            if (env.CHANGE_FORK?.trim()) {
              error('Fork pull requests are not allowed on the shared Jenkins agent.')
            }
            if (env.CHANGE_TARGET != 'main') {
              error('Only pull requests targeting main are allowed on this agent.')
            }
            if (!env.CHANGE_BRANCH?.trim()) {
              error('Cannot verify pull request source branch; refusing shared-agent build.')
            }
          }
        }
        sh '''
          set -eu
          git rev-parse HEAD
          mise --version
        '''
      }
    }

    stage('Install current Node.js LTS patches') {
      steps {
        sh 'mise install node@22 node@24 node@26'
      }
    }

    stage('Validate AI skills') {
      steps {
        sh 'mise exec node@24 -- node scripts/validate-ai-skills.mjs'
      }
    }

    stage('Prepare PR merge test') {
      when { changeRequest target: 'main' }
      steps {
        sh '''
          set -eu
          # Jenkins checks out the PR head. Test the prospective merge with main,
          # while keeping HEAD at the PR commit for the GitHub status context.
          git fetch --no-tags origin +refs/heads/main:refs/remotes/origin/main
          git -c user.name='PipeX CI' -c user.email='ci@localhost' merge --no-commit --no-ff origin/main
          echo 'PR working tree now contains the proposed merge with main.'
        '''
      }
    }

    stage('Quality / Node 26') {
      steps {
        sh '''
          set -eu
          mise exec node@26 -- bash -c '
            set -eu
            node --version
            npm --version
            npm ci --ignore-scripts --no-audit --no-fund
            export PIPEX_JUNIT_DIR="$WORKSPACE/.artifacts/junit/node26"
            PIPEX_REQUIRE_POST_QUANTUM=1 npm run quality:ci
          '
        '''
      }
      post {
        always {
          junit testResults: '.artifacts/junit/node26/*.xml', allowEmptyResults: true, skipPublishingChecks: false
        }
      }
    }

    stage('Quality / Node 22') {
      steps {
        sh '''
          set -eu
          mise exec node@22 -- bash -c '
            set -eu
            node --version
            npm --version
            npm ci --ignore-scripts --no-audit --no-fund
            export PIPEX_JUNIT_DIR="$WORKSPACE/.artifacts/junit/node22"
            npm run quality:ci
          '
        '''
      }
      post {
        always {
          junit testResults: '.artifacts/junit/node22/*.xml', allowEmptyResults: true, skipPublishingChecks: false
        }
      }
    }

    stage('Quality / Node 24') {
      steps {
        sh '''
          set -eu
          mise exec node@24 -- bash -c '
            set -eu
            node --version
            npm --version
            npm ci --ignore-scripts --no-audit --no-fund
            export PIPEX_JUNIT_DIR="$WORKSPACE/.artifacts/junit/node24"
            PIPEX_REQUIRE_POST_QUANTUM=1 npm run quality:ci
          '
        '''
      }
      post {
        always {
          junit testResults: '.artifacts/junit/node24/*.xml', allowEmptyResults: true, skipPublishingChecks: false
        }
      }
    }

    stage('Native Rust quality / Node 24') {
      steps {
        sh '''
          set -eu
          # The shared agent must have an administrator-provisioned rustup.
          # Do not silently skip a native gate or download an installer in CI.
          command -v rustup >/dev/null || {
            echo 'Native CI requires rustup on the Linux build agent.' >&2
            exit 1
          }
          rustup toolchain install 1.88.0 --profile minimal --component rustfmt --component clippy
          rustup run 1.88.0 rustc --version
          rustup run 1.88.0 cargo fmt --all -- --check
          rustup run 1.88.0 cargo test --workspace --locked
          rustup run 1.88.0 cargo clippy --workspace --all-targets --locked -- -D warnings
          rustup run 1.88.0 cargo build --locked -p pipex-napi
          cp target/debug/libpipex_napi.so target/pipex_napi.node
          mise exec node@24 -- node native/smoke.mjs
          mise exec node@24 -- node native/manifest-smoke.mjs
        '''
      }
    }

    stage('Dependency audit') {
      steps {
        sh 'mise exec node@24 -- npm audit --audit-level=high'
      }
    }

    stage('GitHub dependency consumer') {
      when { not { changeRequest() } }
      options {
        timeout(time: 10, unit: 'MINUTES')
      }
      steps {
        sh '''
          set -eu
          REF="$(git rev-parse HEAD)"
          case "$REF" in
            *[!0-9a-f]*|'') echo "Invalid commit SHA" >&2; exit 2 ;;
          esac
          test "${#REF}" -eq 40
          export PIPEX_GITHUB_INSTALL_SPEC="github:Snyxex/PipeX#$REF"
          mise exec node@24 -- npm run test:consumer:github
        '''
      }
    }

    stage('Archive package') {
      steps {
        sh '''
          set -eu
          mkdir -p .artifacts
          mise exec node@24 -- npm pack --ignore-scripts --pack-destination .artifacts
          test -f dist/index.mjs
          test -f dist/index.d.mts
          mise exec node@24 -- npm exec -- node scripts/verify-packed-consumer.mjs
        '''
        archiveArtifacts artifacts: '.artifacts/*.tgz,dist/**', fingerprint: true
      }
    }
  }

  post {
    cleanup {
      script {
        if (getContext(hudson.FilePath)) {
          deleteDir()
        } else {
          echo 'Skipping workspace cleanup: no workspace context available.'
        }
      }
    }
  }
}
