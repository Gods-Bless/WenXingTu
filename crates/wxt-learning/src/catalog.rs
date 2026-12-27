//! The seed catalog is separate from all student records. Only a hit in a
//! student's own exchanges can put a node or proposition on their map.
use crate::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: &'static str,
    pub role: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    pub key: &'static str,
    pub kind: Kind,
    pub label: &'static str,
    pub condition: &'static str,
    pub members: &'static [Member],
    pub provenance: &'static str,
}

pub fn definition(key: &str) -> Option<&'static Definition> {
    definition_at(crate::CATALOG_VERSION, key)
}

/// Every historical archive must use only the vocabulary of its own edition.
pub fn definition_at(catalog_version: u32, key: &str) -> Option<&'static Definition> {
    match catalog_version {
        1 => CATALOG.iter().find(|item| item.key == key),
        2 => CATALOG
            .iter()
            .chain(additions::V2)
            .find(|item| item.key == key),
        3 => CATALOG
            .iter()
            .chain(additions::V2)
            .chain(V3)
            .find(|item| item.key == key),
        _ => None,
    }
}

const fn concept(key: &'static str, label: &'static str) -> Definition {
    Definition {
        key,
        kind: Kind::Concept,
        label,
        condition: "",
        members: &[],
        provenance: "问星图教学词表",
    }
}

macro_rules! relation {
    ($key:literal,$label:literal,$condition:literal,$provenance:literal, $($id:literal=>$role:literal),+ $(,)?) => {
        Definition {
            key:$key,kind:Kind::Relation,label:$label,condition:$condition,provenance:$provenance,
            members:&[$(Member{key:$id,role:$role}),+],
        }
    }
}

pub(crate) static CATALOG: &[Definition] = &[
    concept("buoyancy", "浮力"),
    concept("density", "密度"),
    concept("gravity", "重力"),
    concept("g", "重力加速度"),
    concept("mass", "质量（物理）"),
    concept("volume", "体积"),
    concept("displacement", "排开液体的体积"),
    concept("floating", "漂浮"),
    concept("hull", "船体结构"),
    concept("light", "光与光源"),
    concept("shadow", "影子"),
    concept("reflection", "光的反射"),
    concept("scattering", "光的散射"),
    concept("moon", "月球"),
    concept("phase", "月相"),
    concept("tilt", "地轴倾斜"),
    concept("season", "四季"),
    concept("vapor", "水蒸气"),
    concept("condensation", "凝结"),
    concept("drop", "水珠"),
    concept("evaporation", "蒸发"),
    concept("heat", "热量"),
    concept("plant", "植物"),
    concept("photosynthesis", "光合作用"),
    concept("co2", "二氧化碳"),
    concept("oxidation", "氧化反应"),
    concept("iron", "铁"),
    concept("fraction", "分数"),
    concept("denominator", "分母"),
    concept("area", "面积"),
    concept("triangle", "三角形"),
    concept("libai", "李白"),
    concept("moon_poem", "月下独酌"),
    concept("image", "诗歌意象"),
    concept("metaphor", "比喻"),
    concept("personification", "拟人"),
    concept("tang", "唐代"),
    concept("dunhuang", "敦煌"),
    concept("silk_road", "丝绸之路"),
    concept("algorithm", "算法"),
    concept("binary_search", "二分查找"),
    concept("ordered", "有序数据"),
    relation!("density_ratio","质量与体积之比决定平均密度","同一物体或同一份物质的质量和体积，体积大于零","平均密度的定义",
        "mass"=>"分子","volume"=>"分母","density"=>"比值"),
    relation!("float_balance","浮稳时浮力与重力平衡","物体自由静止漂浮，竖直方向只受重力和浮力。比较前后时，总重不变才有浮力不变","受力平衡",
        "floating"=>"前提","gravity"=>"向下","buoyancy"=>"向上"),
    relation!("buoyancy_law","浮力等于排开液体的重力","静止且密度均匀的液体中，浮力大小等于液体密度、重力加速度与排开液体体积三者的乘积","阿基米德原理",
        "density"=>"液体密度","g"=>"重力加速度","displacement"=>"排开的液体体积","buoyancy"=>"乘积"),
    relation!("fixed_volume","同样排水体积下液体越密，浮力越大","液体密度均匀，重力加速度相同，排开液体的体积固定。完全浸没的刚性物体符合体积条件","阿基米德原理",
        "density"=>"液体的变化量","displacement"=>"保持不变","g"=>"保持不变","buoyancy"=>"随液体密度增大"),
    relation!("float_volume","同重浮稳时液体越密，排开液体的体积越小","同一地点，总重不变，物体在两种液体中均自由静止漂浮，浮力不变","受力平衡与阿基米德原理",
        "floating"=>"前提","gravity"=>"保持不变","buoyancy"=>"不变","density"=>"液体密度增大","displacement"=>"减小"),
    relation!("float_load","增加载重后重新浮稳，浮力增大","总重增加且仍能自由静止漂浮。液体密度和重力加速度不变时才可直接推出排水体积增大","受力平衡与阿基米德原理",
        "gravity"=>"总重增加","floating"=>"重新浮稳","buoyancy"=>"增大"),
    relation!("hull_volume","空心船体能以较小的平均密度排开足量水","敞口船也能漂浮。相同质量的材料制成中空船体，扩大可排水的空间，在水漫过船舷前就能排开与船和载荷总重相等的水","船体设计与阿基米德原理",
        "hull"=>"结构","density"=>"整船平均密度","displacement"=>"排水空间","floating"=>"可能结果"),
    relation!("cast_shadow","光路被挡，背光处形成影子","有光照和遮挡物，背光处接收到的光较少","光的直线传播",
        "light"=>"照明","shadow"=>"遮挡结果"),
    relation!("two_lights","来自不同方向的两束光能形成不同影区","光源有一定间距，两条光路分别被遮挡。影区可能重叠，数量和明暗由几何位置决定","光路叠加",
        "light"=>"两个位置","shadow"=>"可重叠的影区"),
    relation!("moon_light","月亮反射太阳光","讨论通常看到的月面可见光","光的反射",
        "moon"=>"反射体","light"=>"太阳","reflection"=>"光路"),
    relation!("moon_phase","观察到的受光部分变化形成月相","月球绕地球运行，太阳照亮约半个月球，地球上的人看到受光部分的比例改变。区别于月食","日地月相对位置",
        "moon"=>"绕地球运行","light"=>"太阳","phase"=>"看到的形状"),
    relation!("tilt_seasons","地轴倾斜与公转引起四季变化","地球公转过程中，地轴相对公转轨道平面的倾角近似不变，不同纬度的日照角度和昼长随之变化","地球运动与太阳辐射",
        "tilt"=>"条件","season"=>"周年变化"),
    relation!("condense_water","水蒸气遇冷凝结成水珠","空气降温达到露点，水蒸气凝结成液态水。仅仅变冷未必达到条件","水的相变",
        "vapor"=>"来源","condensation"=>"过程","drop"=>"结果"),
    relation!("evaporation_heat","蒸发吸热可以降温","液体蒸发从周围吸热，热量没有被充分补充","水的相变与能量转移",
        "evaporation"=>"过程","heat"=>"从周围吸收"),
    relation!("plant_carbon","绿色植物通过光合作用利用二氧化碳","适宜光照下，绿色植物利用二氧化碳和水合成有机物","光合作用",
        "plant"=>"生物","photosynthesis"=>"过程","co2"=>"碳源"),
    relation!("iron_rust","铁生锈涉及氧化反应","普通环境中铁与氧和水等作用生成铁锈","金属腐蚀",
        "iron"=>"材料","oxidation"=>"反应"),
    relation!("fraction_add","同分母分数的加法","以同一个整体为单位，等分的份数相同，先把分子相加，分母保持不变，再按需约分","分数的单位",
        "fraction"=>"相加对象","denominator"=>"决定分数单位"),
    relation!("triangle_area","三角形面积等于底乘对应的高除以二","平面三角形，所用的高与选取的底边垂直","全等三角形拼成平行四边形",
        "triangle"=>"图形","area"=>"底乘高的一半"),
    relation!("poem_three","诗中三位是诗人、明月与影子","《月下独酌》其一中诗人把明月和自己的影子算作同伴","李白《月下独酌》其一",
        "libai"=>"诗人","moon_poem"=>"文本","image"=>"明月","shadow"=>"诗中的影子"),
    relation!("tang_poet","李白是唐代诗人","按诗人生活的年代归类","中国文学史常识",
        "libai"=>"人物","tang"=>"时代"),
    relation!("silk_exchange","丝绸之路促进敦煌文化交流","不同地区的往来与交流有助于理解敦煌艺术的多样性，不能据此推断每一件作品的具体来源","丝路沿线历史地理",
        "silk_road"=>"交流通道","dunhuang"=>"沿线地点"),
    relation!("binary_order","常规二分查找依赖有序数据","按大小比较并排除一半搜索区间时，待查序列必须满足相应的有序条件","二分查找的区间不变性",
        "binary_search"=>"算法","ordered"=>"前提"),
];

mod additions;

static V3: &[Definition] = &[
    concept("inertia_law", "牛顿第一定律（惯性定律）"),
    concept("net_force", "合外力"),
    concept("motion_state", "运动状态"),
    concept("hot_air_balloon", "热气球"),
    concept("geosynchronous", "地球同步轨道"),
    concept("rotation_period", "地球自转周期"),
    relation!("inertia_motion","合外力为零时，物体保持静止或匀速直线运动","在惯性参考系中，物体所受各外力的矢量和为零时，速度保持不变","牛顿第一定律",
        "inertia_law"=>"规律","net_force"=>"受力条件","motion_state"=>"速度不变"),
    relation!("balloon_lift","热气球静止起升时，浮力需大于总重","近地面静止空气中，自由释放时忽略阻力和其他外力。加热使开口气囊内的空气密度降低，总重包含气囊、载荷和内部空气","阿基米德原理与牛顿第二定律",
        "hot_air_balloon"=>"对象","density"=>"空气密度","buoyancy"=>"向上的力","gravity"=>"整体的重力"),
    relation!("sync_period","地球同步卫星的公转周期等于地球自转周期","这里的自转周期为一个恒星日。要相对地面静止，还须沿赤道面内的圆轨道与地球自转同向运行","地球同步轨道与地球静止轨道的定义",
        "geosynchronous"=>"轨道","rotation_period"=>"比较基准"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn definitions_have_unique_ids_and_roles_resolving_to_known_nodes() {
        let mut seen = BTreeSet::new();
        for d in CATALOG.iter().chain(additions::V2).chain(V3) {
            assert!(seen.insert(d.key));
            assert!(!d.label.is_empty() && !d.provenance.is_empty());
            assert!(
                d.key
                    .bytes()
                    .all(|ch| ch.is_ascii_lowercase() || ch == b'_' || ch.is_ascii_digit())
            );
            if d.kind == Kind::Concept {
                assert!(d.members.is_empty());
                continue;
            }
            assert!(!d.condition.is_empty() && d.members.len() >= 2);
            let mut members = BTreeSet::new();
            for m in d.members {
                assert!(members.insert(m.key));
                assert_eq!(definition(m.key).unwrap().kind, Kind::Concept);
                assert!(!m.role.is_empty());
            }
        }
        // These identifiers are also used when assembling teaching requests.
        for key in [
            "poem_three",
            "cast_shadow",
            "two_lights",
            "float_balance",
            "float_load",
            "float_volume",
            "fixed_volume",
            "hull_volume",
            "buoyancy_law",
        ] {
            assert_eq!(definition(key).unwrap().kind, Kind::Relation);
        }
    }
}
