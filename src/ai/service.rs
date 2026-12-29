//! The online services that can read documents, and what is different between them.

/// An online service. The user has an own API key for each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Claude,
    OpenAi,
}

impl Service {
    pub const ALL: [Self; 2] = [Self::Claude, Self::OpenAi];

    /// For forms.
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenAi => "openai",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// What reads the documents.
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::OpenAi => "OpenAI",
        }
    }

    /// Who gets the documents.
    pub fn company(self) -> &'static str {
        match self {
            Self::Claude => "Anthropic",
            Self::OpenAi => "OpenAI",
        }
    }

    /// The ids and names of its models. The first one is used unless the user
    /// chooses another.
    pub fn models(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Claude => &[
                ("claude-sonnet-5-6", "Claude Sonnet 5.6"),
                ("claude-opus-5-6", "Claude Opus 5.6"),
                ("claude-haiku-5-5", "Claude Haiku 5.5"),
            ],
            Self::OpenAi => &[
                ("gpt-6.2-sol", "GPT-6.2 Sol"),
                ("gpt-6.3-astra", "GPT-6.3 Astra"),
                ("gpt-6-luna", "GPT-6 Luna"),
            ],
        }
    }

    pub fn default_model(self) -> &'static str {
        self.models()[0].0
    }

    /// The service of one of the models above.
    pub fn of_model(model: &str) -> Option<Self> {
        let has = |s: &Self| s.models().iter().any(|(id, _)| *id == model);
        Self::ALL.into_iter().find(has)
    }

    /// The environment variable for its key. Our own names, because other programs
    /// use the usual ones: Claude Code with ANTHROPIC_API_KEY would bill the API and
    /// not the user's plan.
    pub fn variable(self) -> &'static str {
        match self {
            Self::Claude => "LASTSAFEDAY_ANTHROPIC_KEY",
            Self::OpenAi => "LASTSAFEDAY_OPENAI_KEY",
        }
    }

    /// Where the user gets a key.
    pub fn site(self) -> &'static str {
        match self {
            Self::Claude => "platform.claude.com",
            Self::OpenAi => "platform.openai.com",
        }
    }

    /// What people pay for already, and which has no API key.
    pub fn subscription(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::OpenAi => "ChatGPT",
        }
    }

    /// How its keys start.
    pub fn key_start(self) -> &'static str {
        match self {
            Self::Claude => "sk-ant-",
            Self::OpenAi => "sk-",
        }
    }

    /// Roughly what one document costs with the first model.
    pub fn cost(self) -> &'static str {
        match self {
            Self::Claude | Self::OpenAi => "2 to 4 cents",
        }
    }
}
