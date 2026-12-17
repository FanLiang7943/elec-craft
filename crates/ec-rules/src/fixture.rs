//! Model builder for unit tests.

use ec_model::*;

pub struct Fixture {
    pub model: Model,
}

impl Fixture {
    pub fn new() -> Self {
        Self {
            model: Model::new(Project {
                id: ProjectId::generate(),
                rev: 1,
                code: "T".into(),
                name: "Test".into(),
            }),
        }
    }

    pub fn node(&mut self, aspect: Aspect, code: &str, parent: Option<NodeId>) -> NodeId {
        let id = NodeId::generate();
        self.model.put(Object::Node(StructureNode {
            id,
            rev: 1,
            aspect,
            code: code.into(),
            description: String::new(),
            parent,
        }));
        id
    }

    pub fn device(&mut self, tag: &str, placement: Placement, pins: &[&str]) -> DeviceId {
        let id = DeviceId::generate();
        self.model.put(Object::Device(Device {
            id,
            rev: 1,
            tag: tag.into(),
            placement,
            article: None,
            description: String::new(),
            attributes: Default::default(),
        }));
        for name in pins {
            self.pin(PinOwner::Device(id), name);
        }
        id
    }

    pub fn pin(&mut self, owner: PinOwner, name: &str) -> PinId {
        let id = PinId::generate();
        self.model.put(Object::Pin(Pin {
            id,
            rev: 1,
            owner,
            name: name.into(),
        }));
        id
    }

    pub fn strip(&mut self, tag: &str) -> StripId {
        let id = StripId::generate();
        self.model.put(Object::Strip(TerminalStrip {
            id,
            rev: 1,
            tag: tag.into(),
            placement: Placement::default(),
            description: String::new(),
        }));
        id
    }

    pub fn terminal(&mut self, strip: StripId, name: &str, position: u32) -> TerminalId {
        let id = TerminalId::generate();
        self.model.put(Object::Terminal(Terminal {
            id,
            rev: 1,
            strip,
            name: name.into(),
            position,
            bridge: None,
        }));
        self.pin(PinOwner::Terminal(id), "1");
        self.pin(PinOwner::Terminal(id), "2");
        id
    }

    pub fn terminal_pin(&self, terminal: TerminalId, name: &str) -> PinId {
        self.model
            .pins_of(PinOwner::Terminal(terminal))
            .find(|p| p.name == name)
            .unwrap()
            .id
    }

    pub fn device_pin(&self, device: DeviceId, name: &str) -> PinId {
        self.model
            .pins_of(PinOwner::Device(device))
            .find(|p| p.name == name)
            .unwrap()
            .id
    }

    pub fn connect(&mut self, from: PinId, to: PinId) -> ConnectionId {
        let id = ConnectionId::generate();
        self.model.put(Object::Connection(Connection {
            id,
            rev: 1,
            from,
            to,
            core: None,
            cross_section_mm2: None,
            color: None,
            potential_name: None,
        }));
        id
    }
}
