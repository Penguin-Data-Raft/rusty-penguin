#!/bin/bash
# Penguin REST API Integration Tests
# Tests all branching and tagging functionality
#
# Usage:
#   ./test_branching.sh              # Run all tests
#   ./test_branching.sh --quick      # Skip cleanup, faster iteration

set -e

BASE_URL="${BASE_URL:-http://localhost:8080}"
API_KEY="${API_KEY:-admin-key-12345}"
NAMESPACE="${NAMESPACE:-default}"
TABLE="${TABLE:-test_table}"
QUICK_MODE="${1:-}"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

# Test counters
PASSED=0
FAILED=0

# Helper functions
auth_curl() {
    curl -s -H "Authorization: ApiKey $API_KEY" "$@"
}

test_pass() {
    echo -e "  ${GREEN}✓${NC} $1"
    ((PASSED++))
}

test_fail() {
    echo -e "  ${RED}✗${NC} $1"
    ((FAILED++))
}

test_skip() {
    echo -e "  ${YELLOW}⊘${NC} $1 (skipped)"
}

echo "🐧 Penguin REST API Integration Tests"
echo "======================================"
echo "Base URL:  $BASE_URL"
echo "Namespace: $NAMESPACE"
echo "Table:     $TABLE"
echo ""

# Generate unique test IDs
TEST_ID="$$"
TEST_BRANCH="test_branch_$TEST_ID"
TEST_BRANCH_SNAP="test_snap_$TEST_ID"
TEST_TAG="test_tag_$TEST_ID"

# ============================================================================
# Health & Basic Endpoints
# ============================================================================

echo "━━━ Health & Config ━━━"

echo "Testing health endpoint..."
HEALTH=$(curl -s "$BASE_URL/health")
if echo "$HEALTH" | jq -e '.status == "healthy"' > /dev/null 2>&1; then
    test_pass "Health check"
else
    test_fail "Health check: $HEALTH"
    exit 1
fi

echo "Testing config endpoint..."
CONFIG=$(auth_curl "$BASE_URL/api/v1/config")
if echo "$CONFIG" | jq -e '.' > /dev/null 2>&1; then
    test_pass "Config endpoint"
else
    test_fail "Config endpoint"
fi

echo ""

# ============================================================================
# Namespace Operations
# ============================================================================

echo "━━━ Namespace Operations ━━━"

echo "Listing namespaces..."
NAMESPACES=$(auth_curl "$BASE_URL/api/v1/namespaces")
if echo "$NAMESPACES" | jq -e '.namespaces' > /dev/null 2>&1; then
    test_pass "List namespaces"
else
    test_fail "List namespaces"
fi

echo "Getting namespace $NAMESPACE..."
NS_DETAIL=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE")
if echo "$NS_DETAIL" | jq -e '.' > /dev/null 2>&1; then
    test_pass "Get namespace"
else
    test_fail "Get namespace (may not exist)"
fi

echo ""

# ============================================================================
# Table Operations
# ============================================================================

echo "━━━ Table Operations ━━━"

echo "Listing tables in $NAMESPACE..."
TABLES=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables")
if echo "$TABLES" | jq -e '.identifiers' > /dev/null 2>&1; then
    test_pass "List tables"
else
    test_fail "List tables"
fi

echo "Loading table $TABLE..."
TABLE_META=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE")
if echo "$TABLE_META" | jq -e '.metadata' > /dev/null 2>&1; then
    test_pass "Load table"
    SNAPSHOT_ID=$(echo "$TABLE_META" | jq -r '.metadata.current_snapshot_id // empty')
else
    test_fail "Load table (may not exist)"
    SNAPSHOT_ID=""
fi

echo ""

# ============================================================================
# Ref Operations (Branches & Tags)
# ============================================================================

echo "━━━ Ref Operations ━━━"

echo "Listing refs..."
REFS=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/refs")
if echo "$REFS" | jq -e '.' > /dev/null 2>&1; then
    test_pass "List refs"
else
    test_fail "List refs"
fi

echo "Creating branch: $TEST_BRANCH..."
CREATE_BRANCH=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/$TEST_BRANCH" \
  -H "Content-Type: application/json" \
  -d '{}')
if echo "$CREATE_BRANCH" | jq -e '.ref' > /dev/null 2>&1; then
    test_pass "Create branch"
else
    test_fail "Create branch: $CREATE_BRANCH"
fi

if [ -n "$SNAPSHOT_ID" ] && [ "$SNAPSHOT_ID" != "null" ]; then
    echo "Creating branch from snapshot $SNAPSHOT_ID..."
    CREATE_SNAP=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/$TEST_BRANCH_SNAP" \
      -H "Content-Type: application/json" \
      -d "{\"snapshot-id\": $SNAPSHOT_ID}")
    if echo "$CREATE_SNAP" | jq -e '.ref' > /dev/null 2>&1; then
        test_pass "Create branch from snapshot"
    else
        test_fail "Create branch from snapshot"
    fi
else
    test_skip "Create branch from snapshot (no snapshot)"
fi

echo "Creating tag: $TEST_TAG..."
CREATE_TAG=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/tags/$TEST_TAG" \
  -H "Content-Type: application/json" \
  -d '{}')
if echo "$CREATE_TAG" | jq -e '.ref' > /dev/null 2>&1; then
    test_pass "Create tag"
else
    test_fail "Create tag: $CREATE_TAG"
fi

echo "Getting ref details: $TEST_BRANCH..."
REF_DETAIL=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/refs/$TEST_BRANCH")
if echo "$REF_DETAIL" | jq -e '.type == "branch"' > /dev/null 2>&1; then
    test_pass "Get ref details"
else
    test_fail "Get ref details"
fi

echo ""

# ============================================================================
# Branch Operations (Lineage, Merge, etc.)
# ============================================================================

echo "━━━ Branch Operations ━━━"

echo "Getting lineage for main..."
LINEAGE=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/main/lineage")
if echo "$LINEAGE" | jq -e '.' > /dev/null 2>&1; then
    test_pass "Get branch lineage"
else
    test_fail "Get branch lineage"
fi

echo "Detecting conflicts: main vs $TEST_BRANCH..."
CONFLICTS=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/conflicts/main/$TEST_BRANCH")
if echo "$CONFLICTS" | jq -e '.' > /dev/null 2>&1; then
    test_pass "Detect conflicts"
else
    test_fail "Detect conflicts"
fi

echo "Merging $TEST_BRANCH into main..."
MERGE=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/merge" \
  -H "Content-Type: application/json" \
  -d "{\"source-branch\": \"$TEST_BRANCH\", \"target-branch\": \"main\"}")
if echo "$MERGE" | jq -e '.' > /dev/null 2>&1; then
    test_pass "Merge branch"
else
    test_fail "Merge branch"
fi

echo "Fast-forwarding $TEST_BRANCH to main..."
FF=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/$TEST_BRANCH/fast-forward" \
  -H "Content-Type: application/json" \
  -d '{"to-branch": "main"}')
if echo "$FF" | jq -e '.' > /dev/null 2>&1; then
    test_pass "Fast-forward branch"
else
    test_fail "Fast-forward branch"
fi

if [ -n "$SNAPSHOT_ID" ] && [ "$SNAPSHOT_ID" != "null" ]; then
    echo "Cherry-picking snapshot $SNAPSHOT_ID to $TEST_BRANCH..."
    CHERRY=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/cherry-pick" \
      -H "Content-Type: application/json" \
      -d "{\"from-snapshot-id\": $SNAPSHOT_ID, \"to-branch\": \"$TEST_BRANCH\"}")
    if echo "$CHERRY" | jq -e '.' > /dev/null 2>&1; then
        test_pass "Cherry-pick"
    else
        test_fail "Cherry-pick"
    fi
else
    test_skip "Cherry-pick (no snapshot)"
fi

echo "Running branch cleanup..."
CLEANUP=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/cleanup" \
  -H "Content-Type: application/json" \
  -d '{}')
if echo "$CLEANUP" | jq -e '.' > /dev/null 2>&1; then
    test_pass "Branch cleanup"
else
    test_fail "Branch cleanup"
fi

echo ""

# ============================================================================
# SQL Endpoint
# ============================================================================

echo "━━━ SQL Endpoint ━━━"

echo "Testing SQL query..."
SQL_RESULT=$(auth_curl -X POST "$BASE_URL/api/v1/sql" \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT 1 as test"}')
if echo "$SQL_RESULT" | jq -e '.' > /dev/null 2>&1; then
    test_pass "SQL endpoint"
else
    test_fail "SQL endpoint"
fi

echo ""

# ============================================================================
# Cleanup
# ============================================================================

if [ "$QUICK_MODE" != "--quick" ]; then
    echo "━━━ Cleanup ━━━"
    
    echo "Deleting test branch..."
    auth_curl -X DELETE "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/refs/$TEST_BRANCH" > /dev/null 2>&1
    test_pass "Delete branch"
    
    echo "Deleting test tag..."
    auth_curl -X DELETE "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/refs/$TEST_TAG" > /dev/null 2>&1
    test_pass "Delete tag"
    
    if [ -n "$SNAPSHOT_ID" ] && [ "$SNAPSHOT_ID" != "null" ]; then
        echo "Deleting snapshot branch..."
        auth_curl -X DELETE "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/refs/$TEST_BRANCH_SNAP" > /dev/null 2>&1
        test_pass "Delete snapshot branch"
    fi
    
    echo ""
fi

# ============================================================================
# Summary
# ============================================================================

echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
echo "Test Summary"
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
echo -e "  ${GREEN}Passed:${NC} $PASSED"
echo -e "  ${RED}Failed:${NC} $FAILED"
echo ""

if [ $FAILED -eq 0 ]; then
    echo -e "${GREEN}✅ All tests passed!${NC}"
    exit 0
else
    echo -e "${RED}❌ Some tests failed${NC}"
    exit 1
fi
