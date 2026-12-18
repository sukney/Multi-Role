//! 角色数据范围：计算用户最终可见的用户 ID 与部门 ID 集合。

use std::collections::{HashMap, HashSet};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DataScope {
    #[default]
    All,
    Org,
    OrgAndChildren,
    Custom,
    #[serde(alias = "self_only", rename = "self")]
    SelfOnly,
}

impl DataScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Org => "org",
            Self::OrgAndChildren => "org_and_children",
            Self::Custom => "custom",
            Self::SelfOnly => "self",
        }
    }

    pub fn parse(value: &str) -> AppResultStr {
        match value {
            "all" => Ok(Self::All),
            "org" => Ok(Self::Org),
            "org_and_children" => Ok(Self::OrgAndChildren),
            "custom" => Ok(Self::Custom),
            "self" => Ok(Self::SelfOnly),
            "self_only" => Ok(Self::SelfOnly),
            _ => Err("无效的数据权限范围"),
        }
    }
}

type AppResultStr = Result<DataScope, &'static str>;

#[derive(Debug, Clone)]
pub struct OrgNode {
    pub id: i64,
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct DataAccess {
    pub all: bool,
    pub user_ids: HashSet<i64>,
    /// 可访问用户所属的部门；self 不会把同部门其他用户加入此集合。
    pub org_ids: HashSet<i64>,
    /// 部门树可见范围；self 额外包含本人部门，便于维护归属。
    pub org_tree_ids: HashSet<i64>,
}

impl DataAccess {
    /// 多角色取并集：all 优先，部门范围扩展子孙，self 仅增加本人。
    pub fn resolve(
        actor_id: i64,
        actor_org_id: Option<i64>,
        roles: &[(DataScope, Vec<i64>)],
        orgs: &[OrgNode],
    ) -> Self {
        if roles.iter().any(|(scope, _)| *scope == DataScope::All) {
            return Self {
                all: true,
                ..Default::default()
            };
        }

        let mut access = Self::default();
        let mut roots = HashSet::new();
        let mut include_children = false;
        for (scope, custom_ids) in roles {
            match scope {
                DataScope::All => {}
                DataScope::Org => {
                    if let Some(id) = actor_org_id {
                        roots.insert(id);
                    }
                }
                DataScope::OrgAndChildren => {
                    if let Some(id) = actor_org_id {
                        roots.insert(id);
                        include_children = true;
                    }
                }
                DataScope::Custom => {
                    roots.extend(custom_ids.iter().copied());
                    include_children = true;
                }
                DataScope::SelfOnly => {
                    access.user_ids.insert(actor_id);
                }
            }
        }
        access.org_ids.extend(roots.iter().copied());
        access.org_tree_ids.extend(access.org_ids.iter().copied());
        if include_children {
            let descendant_ids = descendants(&roots, orgs);
            access.org_ids.extend(descendant_ids.iter().copied());
            access.org_tree_ids.extend(descendant_ids.iter().copied());
        }
        if let Some(id) = actor_org_id {
            if access.user_ids.contains(&actor_id) {
                access.org_tree_ids.insert(id);
            }
        }
        access
    }

    pub fn allows_user(&self, user_id: i64, org_id: Option<i64>) -> bool {
        self.all
            || self.user_ids.contains(&user_id)
            || org_id.is_some_and(|id| self.org_ids.contains(&id))
    }

    pub fn allows_org(&self, org_id: i64) -> bool {
        self.all || self.org_tree_ids.contains(&org_id)
    }
}

/// 返回指定部门自身及其全部子孙部门 ID；坏数据父链不会导致死循环。
pub fn subtree_ids(root: i64, orgs: &[OrgNode]) -> HashSet<i64> {
    let roots = HashSet::from([root]);
    let mut result = roots.clone();
    result.extend(descendants(&roots, orgs));
    result
}

/// 返回 roots 自身以外的全部子孙部门 ID；坏数据父链不会导致死循环。
pub fn descendants(roots: &HashSet<i64>, orgs: &[OrgNode]) -> HashSet<i64> {
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    for org in orgs {
        if let Some(parent_id) = org.parent_id {
            children.entry(parent_id).or_default().push(org.id);
        }
    }
    let mut result = HashSet::new();
    let mut pending: Vec<i64> = roots.iter().copied().collect();
    while let Some(parent_id) = pending.pop() {
        if let Some(ids) = children.get(&parent_id) {
            for id in ids {
                if result.insert(*id) {
                    pending.push(*id);
                }
            }
        }
    }
    result
}

/// 生成用户数据范围条件。all 时不追加条件，避免无意义的 TRUE 表达式。
#[macro_export]
macro_rules! data_access_user_condition {
    ($access:expr, $id:expr, $org:expr) => {{
        use sea_orm::{ColumnTrait, Condition};
        let access = $access;
        if access.all {
            Condition::all()
        } else {
            let mut condition = Condition::any();
            if !access.user_ids.is_empty() {
                condition =
                    condition.add($id.is_in(access.user_ids.iter().copied().collect::<Vec<_>>()));
            }
            if !access.org_ids.is_empty() {
                condition =
                    condition.add($org.is_in(access.org_ids.iter().copied().collect::<Vec<_>>()));
            }
            condition.add(sea_orm::sea_query::Expr::val(false))
        }
    }};
}

/// 生成部门数据范围条件。
#[macro_export]
macro_rules! data_access_org_condition {
    ($access:expr, $id:expr) => {{
        use sea_orm::{ColumnTrait, Condition};
        let access = $access;
        if access.all {
            Condition::all()
        } else if access.org_tree_ids.is_empty() {
            Condition::any().add(sea_orm::sea_query::Expr::val(false))
        } else {
            Condition::any().add($id.is_in(access.org_tree_ids.iter().copied().collect::<Vec<_>>()))
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes() -> Vec<OrgNode> {
        vec![
            OrgNode {
                id: 1,
                parent_id: None,
            },
            OrgNode {
                id: 2,
                parent_id: Some(1),
            },
            OrgNode {
                id: 3,
                parent_id: Some(2),
            },
            OrgNode {
                id: 4,
                parent_id: Some(1),
            },
        ]
    }

    #[test]
    fn data_scope_json_uses_stable_values() {
        for (scope, expected) in [
            (DataScope::All, "all"),
            (DataScope::Org, "org"),
            (DataScope::OrgAndChildren, "org_and_children"),
            (DataScope::Custom, "custom"),
            (DataScope::SelfOnly, "self"),
        ] {
            assert_eq!(serde_json::to_value(scope).unwrap(), expected);
            assert_eq!(
                serde_json::from_value::<DataScope>(expected.into()).unwrap(),
                scope
            );
        }
        assert_eq!(
            serde_json::from_value::<DataScope>("self_only".into()).unwrap(),
            DataScope::SelfOnly
        );
    }

    #[test]
    fn subtree_ids_include_root_and_descendants_only() {
        let orgs = nodes();
        assert_eq!(subtree_ids(2, &orgs), HashSet::from([2, 3]));
        assert_eq!(subtree_ids(1, &orgs), HashSet::from([1, 2, 3, 4]));
        assert_eq!(subtree_ids(99, &orgs), HashSet::from([99]));
    }

    #[test]
    fn resolves_each_scope_and_children() {
        let orgs = nodes();
        let org = DataAccess::resolve(10, Some(2), &[(DataScope::Org, vec![])], &orgs);
        assert_eq!(org.org_ids, HashSet::from([2]));
        let children =
            DataAccess::resolve(10, Some(2), &[(DataScope::OrgAndChildren, vec![])], &orgs);
        assert_eq!(children.org_ids, HashSet::from([2, 3]));
        let custom = DataAccess::resolve(10, Some(2), &[(DataScope::Custom, vec![4])], &orgs);
        assert_eq!(custom.org_ids, HashSet::from([4]));
        let own = DataAccess::resolve(10, Some(2), &[(DataScope::SelfOnly, vec![])], &orgs);
        assert!(own.allows_user(10, Some(2)));
        assert!(!own.allows_user(11, Some(2)));
        assert!(own.allows_org(2));
    }

    #[test]
    fn merges_roles_with_all_taking_priority() {
        let orgs = nodes();
        let access = DataAccess::resolve(
            10,
            Some(2),
            &[(DataScope::SelfOnly, vec![]), (DataScope::Org, vec![])],
            &orgs,
        );
        assert!(access.allows_user(10, None));
        assert!(access.allows_user(11, Some(2)));
        assert!(!access.allows_user(11, Some(3)));
        let all = DataAccess::resolve(
            10,
            None,
            &[(DataScope::All, vec![]), (DataScope::SelfOnly, vec![])],
            &orgs,
        );
        assert!(all.all);
        assert!(all.allows_user(99, None));
    }

    #[test]
    fn no_role_or_org_fails_closed() {
        let access = DataAccess::resolve(10, None, &[(DataScope::Org, vec![])], &nodes());
        assert!(!access.allows_user(10, None));
        assert!(!access.allows_user(11, Some(2)));
    }
}
