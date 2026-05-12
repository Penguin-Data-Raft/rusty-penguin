#!/bin/bash
# Penguin WAP (Write-Audit-Publish) Demo Script
# Demonstrates Iceberg branching workflow against the REST API
#
# Usage:
#   ./demo_wap.sh                    # Use defaults
#   BASE_URL=http://myserver:8080 ./demo_wap.sh
#   NAMESPACE=my_db TABLE=my_table ./demo_wap.sh

set -e

BASE_URL="${BASE_URL:-http://localhost:8080}"
API_KEY="${API_KEY:-admin-key-12345}"
NAMESPACE="${NAMESPACE:-default}"
TABLE="${TABLE:-test_table}"

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Helper function for authenticated requests
auth_curl() {
    curl -s -H "Authorization: ApiKey $API_KEY" "$@"
}

echo -e "${BLUE}🐧 Penguin WAP (Write-Audit-Publish) Demo${NC}"
echo "============================================"
echo "Base URL:  $BASE_URL"
echo "Namespace: $NAMESPACE"
echo "Table:     $TABLE"
echo ""

# 1. Check server health
echo -e "${YELLOW}1️⃣  Checking server health...${NC}"
HEALTH=$(curl -s "$BASE_URL/health")
if echo "$HEALTH" | jq -e '.status == "healthy"' > /dev/null 2>&1; then
    echo -e "${GREEN}✓ Server is healthy${NC}"
else
    echo -e "${RED}✗ Server health check failed${NC}"
    echo "$HEALTH"
    exit 1
fi
echo ""

# 2. List namespaces
echo -e "${YELLOW}2️⃣  Listing namespaces...${NC}"
NAMESPACES=$(auth_curl "$BASE_URL/api/v1/namespaces")
echo "$NAMESPACES" | jq -r '.namespaces[]?.namespace // .namespaces[]? // "No namespaces"' 2>/dev/null || echo "[]"
echo ""

# 3. Check if table exists, create namespace if needed
echo -e "${YELLOW}3️⃣  Checking table $NAMESPACE.$TABLE...${NC}"
TABLE_CHECK=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE" 2>&1)
if echo "$TABLE_CHECK" | jq -e '.metadata' > /dev/null 2>&1; then
    echo -e "${GREEN}✓ Table exists${NC}"
else
    echo -e "${YELLOW}⚠ Table not found - you may need to create it first${NC}"
    echo "  Create via SQL: POST /api/v1/sql"
    echo '  {"query": "CREATE TABLE '$NAMESPACE'.'$TABLE' (id INT, name VARCHAR)"}'
fi
echo ""

# 4. List current refs (branches and tags)
echo -e "${YELLOW}4️⃣  Listing current refs...${NC}"
REFS=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/refs")
if echo "$REFS" | jq -e '.' > /dev/null 2>&1; then
    echo "$REFS" | jq -r 'to_entries[] | "  \(.key): \(.value.type // "branch") -> snapshot \(.value.snapshot_id // .value.snapshot-id // "?")"' 2>/dev/null || echo "  No refs found"
else
    echo "  Could not list refs (table may not exist)"
fi
echo ""

# 5. Create an audit branch
BRANCH_NAME="audit_$(date +%Y%m%d_%H%M%S)"
echo -e "${YELLOW}5️⃣  Creating audit branch: ${BLUE}$BRANCH_NAME${NC}"
CREATE_BRANCH=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/$BRANCH_NAME" \
  -H 'Content-Type: application/json' \
  -d '{}')
if echo "$CREATE_BRANCH" | jq -e '.ref' > /dev/null 2>&1; then
    echo -e "${GREEN}✓ Created branch${NC}"
    echo "$CREATE_BRANCH" | jq -c '.ref'
else
    echo -e "${RED}✗ Failed to create branch${NC}"
    echo "$CREATE_BRANCH"
fi
echo ""

# 6. Create a release tag
TAG_NAME="release_$(date +%Y%m%d)"
echo -e "${YELLOW}6️⃣  Creating release tag: ${BLUE}$TAG_NAME${NC}"
CREATE_TAG=$(auth_curl -X POST "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/tags/$TAG_NAME" \
  -H 'Content-Type: application/json' \
  -d '{}')
if echo "$CREATE_TAG" | jq -e '.ref' > /dev/null 2>&1; then
    echo -e "${GREEN}✓ Created tag${NC}"
else
    echo -e "${RED}✗ Failed to create tag${NC}"
    echo "$CREATE_TAG"
fi
echo ""

# 7. List all refs again
echo -e "${YELLOW}7️⃣  Updated refs list:${NC}"
auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/refs" | \
    jq -r 'to_entries[] | "  \(.key): \(.value.type // "branch")"' 2>/dev/null || echo "  Error listing refs"
echo ""

# 8. Get branch lineage
echo -e "${YELLOW}8️⃣  Branch lineage for main:${NC}"
LINEAGE=$(auth_curl "$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/main/lineage")
if echo "$LINEAGE" | jq -e '.lineage' > /dev/null 2>&1; then
    echo "$LINEAGE" | jq -r '.lineage[]? | "  snapshot \(.snapshot_id): \(.operation // "unknown") @ \(.timestamp_ms // 0 | . / 1000 | strftime("%Y-%m-%d %H:%M:%S"))"' 2>/dev/null || echo "  No lineage"
else
    echo "  Could not get lineage"
fi
echo ""

# Summary
echo -e "${GREEN}✅ WAP Demo Complete!${NC}"
echo ""
echo "📖 What we demonstrated:"
echo "   ✓ Health check and namespace listing"
echo "   ✓ Created audit branch: $BRANCH_NAME"
echo "   ✓ Created release tag: $TAG_NAME"
echo "   ✓ Listed refs and branch lineage"
echo ""
echo "🔜 Next steps in your WAP workflow:"
echo ""
echo "   1. Write data to the audit branch (via Spark/Flink):"
echo "      spark.conf.set('spark.wap.branch', '$BRANCH_NAME')"
echo ""
echo "   2. Run data quality checks via SQL:"
echo "      curl -X POST '$BASE_URL/api/v1/sql' \\"
echo "        -H 'Content-Type: application/json' \\"
echo "        -d '{\"query\": \"SELECT COUNT(*) FROM $NAMESPACE.$TABLE VERSION AS OF \\\"$BRANCH_NAME\\\"\"}'"
echo ""
echo "   3. Publish: Fast-forward main to the audit branch:"
echo "      curl -X POST '$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/branches/main/fast-forward' \\"
echo "        -H 'Authorization: ApiKey $API_KEY' \\"
echo "        -H 'Content-Type: application/json' \\"
echo "        -d '{\"to-branch\": \"$BRANCH_NAME\"}'"
echo ""
echo "   4. Or merge with strategy:"
echo "      curl -X POST '$BASE_URL/api/v1/namespaces/$NAMESPACE/tables/$TABLE/merge' \\"
echo "        -H 'Authorization: ApiKey $API_KEY' \\"
echo "        -H 'Content-Type: application/json' \\"
echo "        -d '{\"source-branch\": \"$BRANCH_NAME\", \"target-branch\": \"main\"}'"
echo ""
echo "📚 See docs/features/WAP_GUIDE.md for complete documentation!"
